//! Screen helper capability decoding, and the command arguments and outcome
//! decoding of the trusted resize supervisor.

use std::time::Duration;

use sandbox_interface::{
    SCREEN_VIEWPORT_MAX_HEIGHT, SCREEN_VIEWPORT_MAX_PIXELS, SCREEN_VIEWPORT_MAX_WIDTH,
    SCREEN_VIEWPORT_MIN_HEIGHT, SCREEN_VIEWPORT_MIN_WIDTH, ScreenStackCapabilities,
    ScreenViewportSize,
};
use serde::Deserialize;

use super::SCREEN_RESIZE_SUPERVISOR;

/// Interpreter that runs the trusted resize supervisor.
pub const SUPERVISOR_PROGRAM: &str = "/usr/bin/python3";

/// Accepts dynamic resize only when the helper advertises the shared viewport range.
pub fn capabilities(stdout: &[u8]) -> ScreenStackCapabilities {
    ScreenStackCapabilities {
        dynamic_resize: matches!(
            serde_json::from_slice::<CapabilityEnvelope>(stdout),
            Ok(CapabilityEnvelope::Object {
                version: 1,
                features: CapabilityFeatures::Object {
                    dynamic_resize: true,
                },
                viewport: CapabilityViewport::Object {
                    min_width: SCREEN_VIEWPORT_MIN_WIDTH,
                    max_width: SCREEN_VIEWPORT_MAX_WIDTH,
                    min_height: SCREEN_VIEWPORT_MIN_HEIGHT,
                    max_height: SCREEN_VIEWPORT_MAX_HEIGHT,
                    max_pixels: SCREEN_VIEWPORT_MAX_PIXELS,
                },
            })
        ),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CapabilityEnvelope {
    Object {
        version: u32,
        features: CapabilityFeatures,
        viewport: CapabilityViewport,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CapabilityFeatures {
    Object { dynamic_resize: bool },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CapabilityViewport {
    Object {
        min_width: u32,
        max_width: u32,
        min_height: u32,
        max_height: u32,
        max_pixels: u64,
    },
}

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
#[path = "_tests_/screen_capabilities_tests.rs"]
mod screen_capabilities_tests;
#[cfg(test)]
#[path = "_tests_/screen_resize_tests.rs"]
mod screen_resize_tests;
