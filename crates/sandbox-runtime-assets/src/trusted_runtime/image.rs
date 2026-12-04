//! Image helper sources, trusted command framing, and capture wire checks.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{IMAGE_COMMAND_OUTPUT_MAX_BYTES, ImageCommandFailure};

use super::command::push_argument;

const LOADER: &str = include_str!("helpers/image_loader.py");
const SIZE_PREFIX: &str = "__SANDBOX_IMAGE_SIZE__=";

const SCRUB_SOURCE: &str = concat!(
    include_str!("helpers/image_accounts.py"),
    include_str!("helpers/image_paths.py"),
    include_str!("helpers/image_processes.py"),
    include_str!("helpers/image_scrub.py"),
    include_str!("helpers/image_cache_cleanup.py"),
);
const STAGING_SOURCE: &str = concat!(
    include_str!("helpers/image_staging.py"),
    include_str!("helpers/image_measure.py"),
);

/// Composes shared image maintenance source with adapter-specific helper definitions.
pub fn helper_source(extension: &str) -> String {
    format!("{SCRUB_SOURCE}{extension}{STAGING_SOURCE}")
}

/// Workload-side wrapper that reports bounded capture and shell status.
pub const CAPTURE_SOURCE: &str = include_str!("helpers/image_capture.py");

/// One image maintenance entry and its success acknowledgment.
pub struct Step {
    /// Function looked up in the image helper namespace.
    pub entry: &'static str,
    /// Exact stdout expected after a successful step.
    pub acknowledgment: &'static str,
}

/// Scrub inherited process, drive, and credential state.
pub const SCRUB: Step = Step {
    entry: "image_scrub_entry",
    acknowledgment: "__SANDBOX_IMAGE_SCRUBBED__",
};

/// Stop the workload and clean its temporary files and caches.
pub const QUIESCE: Step = Step {
    entry: "image_quiesce_entry",
    acknowledgment: "__SANDBOX_IMAGE_QUIESCED__",
};

/// Remove only staging with a trusted completion record.
pub const STAGING: Step = Step {
    entry: "image_staging_entry",
    acknowledgment: "__SANDBOX_IMAGE_STAGING_CLEANED__",
};

/// Measure image size across the selected filesystems.
pub const MEASURE: &str = "image_measure";

/// Builds an isolated image command with an encoded source and argument list.
pub fn root_command(source: &str, entry: &str, arguments: &[&str]) -> String {
    let loader = STANDARD.encode(LOADER);
    let source = STANDARD.encode(source);
    let mut command = format!(
        "/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S \
         -c 'import base64;exec(base64.b64decode(\"{loader}\"))' {source}"
    );
    push_argument(&mut command, entry);
    for argument in arguments {
        command.push(' ');
        let encoded = STANDARD.encode(argument);
        if encoded.is_empty() {
            command.push_str("''");
        } else {
            command.push_str(&encoded);
        }
    }
    command
}

/// Accepts an exact positive decimal image size within the wire integer bound.
pub fn parse_size(stdout: &str) -> Option<u64> {
    stdout
        .strip_prefix(SIZE_PREFIX)
        .filter(|total| !total.starts_with('0') && total.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|total| total.parse().ok())
}

/// Counts the zero bytes that report retained or truncated output.
pub fn capture_bytes(bytes: &[u8]) -> Option<usize> {
    bytes.iter().all(|&byte| byte == 0).then_some(bytes.len())
}

/// Parses the workload shell status from the capture wrapper's stderr.
pub fn capture_status(stderr: &[u8]) -> Option<i16> {
    serde_json::from_slice(stderr).ok()
}

/// Returns only the bounded capture facts for a failed workload command.
pub fn capture_failure(reported_bytes: usize, code: Option<i16>) -> Option<ImageCommandFailure> {
    if code == Some(0) {
        return None;
    }
    Some(ImageCommandFailure {
        exit_code: code.map(|code| i32::from(code).abs()),
        exited: code.is_some_and(|code| code >= 0),
        output_bytes: reported_bytes.min(IMAGE_COMMAND_OUTPUT_MAX_BYTES),
        output_truncated: reported_bytes > IMAGE_COMMAND_OUTPUT_MAX_BYTES,
    })
}
