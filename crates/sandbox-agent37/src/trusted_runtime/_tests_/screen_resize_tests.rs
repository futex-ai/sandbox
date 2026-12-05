//! Exact arguments and replies of the trusted resize supervisor.

use std::time::Duration;

use sandbox_interface::ScreenViewportSize;

use crate::trusted_runtime::SCREEN_RESIZE_SUPERVISOR;

use super::{Outcome, classify, supervisor_arguments};

#[test]
fn supervisor_arguments_preserve_the_budget_and_exact_viewport() {
    let args = supervisor_arguments(
        Duration::from_millis(1234),
        "/custom/bin/screen-helper",
        ScreenViewportSize::new(1280, 800).unwrap(),
    );
    assert_eq!(args.len(), 9);
    assert_eq!(&args[..3], ["-I", "-S", "-c"]);
    assert_eq!(args[3], SCREEN_RESIZE_SUPERVISOR);
    assert_eq!(
        &args[4..],
        ["1234", "/custom/bin/screen-helper", "resize", "1280", "800"]
    );
}

#[test]
fn resize_outcome_requires_a_proven_exit_and_exact_acknowledgment() {
    let viewport = ScreenViewportSize::new(1280, 800).unwrap();
    let ack = br#"{"version":1,"width":1280,"height":800}"#.as_slice();
    for (exit, stdout, expected) in [
        (Some(0), ack, Outcome::Acknowledged),
        (Some(0), b"[1,1280,800]", Outcome::InvalidAcknowledgment),
        (Some(3), ack, Outcome::HelperFailed),
        (Some(124), ack, Outcome::GroupStopped),
        (Some(1), ack, Outcome::Unconfirmed),
        (None, ack, Outcome::Unconfirmed),
    ] {
        assert_eq!(classify(exit, viewport, stdout), expected, "exit {exit:?}");
    }
}
