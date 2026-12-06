//! Wire replies and recorded arguments for the trusted image helper.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::LazyLock,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_instabox::InstaboxSandboxBackend;
use sandbox_runtime_assets::trusted_runtime::image;
use serde_json::json;

use super::{
    image_phases::PhaseReply,
    runtime_routes,
    wire::{Reply, ReplyHold},
};

/// Ordered image entries that the source must complete before snapshot capture.
pub(crate) const ENTRIES: [&str; 7] = [
    "image_scrub_entry",
    "image_quiesce_entry",
    "image_port_tokens_entry",
    "image_port_agent_entry",
    "image_swap_entry",
    "image_staging_entry",
    "image_measure",
];
/// Apparent size returned by the default measurement reply.
pub(crate) const SIZE: u64 = 4_294_967_319;

/// Image-specific scripts and observations, separate from ordinary runtime state.
#[derive(Default)]
pub(crate) struct ImageState {
    /// Optional reply override for an entry's next call.
    pub(crate) replies: BTreeMap<&'static str, Reply>,
    /// Capture replies in workload phase order.
    pub(crate) phases: VecDeque<PhaseReply>,
    /// Image helper calls in dispatch order.
    pub(crate) calls: Vec<ImageCall>,
}

/// The machine, entry name, and decoded arguments of one trusted helper exec.
pub(crate) struct ImageCall {
    /// Exact source machine ID.
    pub(crate) machine: String,
    /// Function dispatched through the loader.
    pub(crate) entry: String,
    /// Arguments passed to that function.
    pub(crate) arguments: Vec<String>,
}

/// Answers an image loader exec and leaves all other runtime commands to their own routes.
pub(super) fn handle(state: &mut ImageState, machine: &str, command: &str) -> Option<Reply> {
    static PREFIX: LazyLock<String> = LazyLock::new(|| {
        let command = image::root_command("fixture", image::MEASURE, &[]);
        let prefix = command.rsplitn(3, ' ').last().unwrap();
        format!("{prefix} ")
    });
    let mut words = command.strip_prefix(PREFIX.as_str())?.split_whitespace();
    let source = words.next()?;
    let entry = words.next()?;
    if !entry.starts_with("image_") {
        return None;
    }
    assert_eq!(
        STANDARD.decode(source).unwrap(),
        InstaboxSandboxBackend::image_helper_source().as_bytes()
    );
    let arguments = words
        .map(|word| String::from_utf8(STANDARD.decode(word.trim_matches('\'')).unwrap()).unwrap())
        .collect();
    let reply = state
        .replies
        .remove(entry)
        .unwrap_or_else(|| success(entry));
    state.calls.push(ImageCall {
        machine: machine.to_owned(),
        entry: entry.to_owned(),
        arguments,
    });
    Some(reply)
}

/// Delays the normal acknowledgment until the test changes machine state.
pub(crate) fn held_success(entry: &str, hold: ReplyHold) -> Reply {
    success(entry).held(Some(hold))
}

fn success(entry: &str) -> Reply {
    let stdout = match entry {
        "image_scrub_entry" => "__SANDBOX_IMAGE_SCRUBBED__",
        "image_quiesce_entry" => "__SANDBOX_IMAGE_QUIESCED__",
        "image_port_tokens_entry" => "__SANDBOX_IMAGE_PORT_TOKENS_REMOVED__",
        "image_port_agent_entry" => "__SANDBOX_IMAGE_PORT_AGENT_PRIVATE__",
        "image_swap_entry" => "__SANDBOX_IMAGE_SWAP_ZEROED__",
        "image_staging_entry" => "__SANDBOX_IMAGE_STAGING_CLEANED__",
        "image_measure" => return with_stdout(format!("__SANDBOX_IMAGE_SIZE__={SIZE}")),
        _ => return Reply::json(200, runtime_routes::exit(49)),
    };
    with_stdout(stdout)
}

fn with_stdout(stdout: impl Into<String>) -> Reply {
    let mut output = runtime_routes::exit(0);
    output["stdout"] = json!(stdout.into());
    Reply::json(200, output)
}
