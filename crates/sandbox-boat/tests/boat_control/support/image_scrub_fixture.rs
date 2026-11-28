//! Scripted root helper acknowledgments for the fake Boat API.

use std::str::SplitAsciiWhitespace;

use sandbox_boat::BoatRuntimeConventions;

use super::{fixture::Fixture, image_fixture, runtime_routes::finished, wire::Reply};

pub const STEPS: [&str; 6] = [
    "image_scrub_entry",
    "image_cache_entry",
    "image_token_entry",
    "image_stop_workload",
    "image_staging_entry",
    "image_measure",
];
pub const SIZE: &str = "__SANDBOX_IMAGE_SIZE__=4294967319";

pub async fn start(phases: &[(usize, i32)], conventions: BoatRuntimeConventions) -> Fixture {
    let fixture = image_fixture::start_with_conventions(phases, conventions).await;
    let acknowledgments = [
        "__SANDBOX_IMAGE_SCRUBBED__",
        "__SANDBOX_IMAGE_CACHES_CLEANED__",
        "__SANDBOX_IMAGE_TOKEN_REMOVED__",
        "__SANDBOX_IMAGE_WORKLOAD_STOPPED__",
        "__SANDBOX_IMAGE_STAGING_CLEANED__",
        SIZE,
    ];
    for (entry, output) in STEPS.into_iter().zip(acknowledgments) {
        set_reply(&fixture, entry, finished(0, output));
    }
    fixture
}

pub fn set_reply(fixture: &Fixture, entry: &'static str, reply: Reply) {
    fixture
        .state
        .lock()
        .unwrap()
        .runtime
        .image_helper_replies
        .insert(entry, reply);
}

pub fn entry_arguments(command: &str) -> Option<(&str, SplitAsciiWhitespace<'_>)> {
    let (_, payload) = command.rsplit_once("' ")?;
    let mut fields = payload.split_ascii_whitespace();
    let _ = fields.next()?;
    let entry = fields.next()?;
    entry.starts_with("image_").then_some((entry, fields))
}
