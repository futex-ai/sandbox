//! Trusted Boat image scrub and measurement under one gated call budget.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{Error, ProviderRef, Result};
use tokio::time::{Instant, timeout_at};

use crate::runtime::configured::TrustedHelperCommand;

use super::configured::BoatSandboxBackend;

macro_rules! image_sources {
    ($($name:literal),+ $(,)?) => {
        concat!($(include_str!(concat!("../trusted_runtime/helpers/image_", $name, ".py")), "\n"),+)
    };
}

const CONTROLLER: &str = "user";
const SCRUB_TIMEOUT: Duration = Duration::from_secs(300);
const SIZE_PREFIX: &str = "__SANDBOX_IMAGE_SIZE__=";

/// Scrubs and measures the source under a shared deadline for all gated calls.
pub(super) async fn scrub_and_measure(
    backend: &BoatSandboxBackend,
    source: &ProviderRef,
) -> Result<u64> {
    let deadline = Instant::now() + SCRUB_TIMEOUT;
    let workload = backend.config.workload_user();
    let conventions = backend.config.runtime_conventions();
    let scrub_arguments = [
        CONTROLLER,
        workload,
        conventions.image_helper_process_name(),
        conventions.image_agent_process_name(),
    ];
    let workload_arguments = [CONTROLLER, workload];
    let controller_arguments = [CONTROLLER];
    let steps = [
        (
            image_sources!("accounts", "paths", "processes", "scrub"),
            "image_scrub_entry",
            scrub_arguments.as_slice(),
            "__SANDBOX_IMAGE_SCRUBBED__",
        ),
        (
            image_sources!("accounts", "paths", "cache_cleanup"),
            "image_cache_entry",
            &workload_arguments,
            "__SANDBOX_IMAGE_CACHES_CLEANED__",
        ),
        (
            image_sources!("accounts", "paths", "token"),
            "image_token_entry",
            &controller_arguments,
            "__SANDBOX_IMAGE_TOKEN_REMOVED__",
        ),
        (
            image_sources!("accounts", "processes"),
            "image_stop_workload",
            &workload_arguments,
            "__SANDBOX_IMAGE_WORKLOAD_STOPPED__",
        ),
        (
            image_sources!("accounts", "paths", "staging"),
            "image_staging_entry",
            &controller_arguments,
            "__SANDBOX_IMAGE_STAGING_CLEANED__",
        ),
    ];
    for (script, entry, arguments, acknowledgment) in steps {
        let command = root_command(script, entry, arguments);
        let stdout =
            run_helper(backend, source, deadline, command, Error::ImageScrubFailed).await?;
        if stdout != acknowledgment {
            return Err(Error::ImageScrubFailed);
        }
    }
    let command = root_command(image_sources!("measure"), "image_measure", &[]);
    let output = run_helper(
        backend,
        source,
        deadline,
        command,
        Error::ImageSizeUnavailable,
    )
    .await?;
    parse_size(&output)
}

fn root_command(source: &str, entry: &str, arguments: &[&str]) -> TrustedHelperCommand {
    let loader = STANDARD.encode(image_sources!("loader"));
    let source = STANDARD.encode(source);
    let mut command = format!(
        "/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S \
         -c 'import base64;exec(base64.b64decode(\"{loader}\"))' {source} {entry}"
    );
    for argument in arguments {
        command.push(' ');
        command.push_str(&STANDARD.encode(argument));
    }
    TrustedHelperCommand::new(command)
}

async fn run_helper(
    backend: &BoatSandboxBackend,
    source: &ProviderRef,
    deadline: Instant,
    command: TrustedHelperCommand,
    failure: Error,
) -> Result<String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(failure);
    }
    let helper = backend.runtime.trusted_helper(source, command, remaining);
    match timeout_at(deadline, helper).await {
        Ok(Ok(output))
            if Instant::now() < deadline && output.normal && output.exit_code == Some(0) =>
        {
            Ok(output.stdout)
        }
        Ok(Err(Error::BackendUnavailable { .. })) | Ok(Ok(_)) | Err(_) => Err(failure),
        Ok(Err(error)) => Err(error),
    }
}

fn parse_size(stdout: &str) -> Result<u64> {
    stdout
        .strip_prefix(SIZE_PREFIX)
        .filter(|total| !total.starts_with('0') && total.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|total| total.parse().ok())
        .ok_or(Error::ImageSizeUnavailable)
}

#[cfg(test)]
#[path = "_tests_/image_scrub_tests.rs"]
mod image_scrub_tests;
