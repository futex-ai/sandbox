//! Command arguments and outcome decoding for the trusted resize supervisor.

use std::time::Duration;

use sandbox_interface::ScreenViewportSize;
use serde::Deserialize;

use super::SCREEN_RESIZE_SUPERVISOR;

/// Interpreter that runs the trusted resize supervisor.
pub const SUPERVISOR_PROGRAM: &str = "/usr/bin/python3";

/// Builds the supervisor arguments for an adapter's execution budget and helper path.
pub fn supervisor_arguments(
    execution: Duration,
    helper: &str,
    viewport: ScreenViewportSize,
) -> Vec<String> {
    vec![
        "-I".to_owned(),
        "-S".to_owned(),
        "-c".to_owned(),
        SCREEN_RESIZE_SUPERVISOR.to_owned(),
        execution.as_millis().to_string(),
        helper.to_owned(),
        "resize".to_owned(),
        viewport.width().to_string(),
        viewport.height().to_string(),
    ]
}

/// Result of a completed transport exchange with the resize supervisor.
#[derive(Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The helper completed with the exact acknowledgment.
    Acknowledged,
    /// The helper completed but its acknowledgment did not match the request.
    InvalidAcknowledgment,
    /// The helper failed or was signaled before its cutoff.
    HelperFailed,
    /// The supervisor stopped the group and reaped the helper.
    GroupStopped,
    /// The adapter lacks a reserved normal exit status from the supervisor.
    Unconfirmed,
}

/// Classifies the exit and acknowledgment after the adapter confirms transport completion.
/// Pass `None` if the supervisor did not exit normally.
pub fn classify(normal_exit: Option<i32>, viewport: ScreenViewportSize, stdout: &[u8]) -> Outcome {
    match normal_exit {
        Some(0) if acknowledges(viewport, stdout) => Outcome::Acknowledged,
        Some(0) => Outcome::InvalidAcknowledgment,
        Some(3) => Outcome::HelperFailed,
        Some(124) => Outcome::GroupStopped,
        _ => Outcome::Unconfirmed,
    }
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum ResizeAcknowledgment {
    Object {
        version: u32,
        width: u32,
        height: u32,
    },
}

fn acknowledges(viewport: ScreenViewportSize, stdout: &[u8]) -> bool {
    matches!(
        serde_json::from_slice::<ResizeAcknowledgment>(stdout),
        Ok(ResizeAcknowledgment::Object {
            version: 1,
            width,
            height,
        }) if width == viewport.width() && height == viewport.height()
    )
}

#[cfg(test)]
#[path = "_tests_/screen_resize_tests.rs"]
mod screen_resize_tests;
