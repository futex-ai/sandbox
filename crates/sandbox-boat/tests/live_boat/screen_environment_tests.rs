//! The opt-in screen test requires a saved snapshot before provider setup.

use std::{env, process::Command};

#[test]
fn live_screen_without_a_snapshot_reports_a_configuration_error() {
    let output = Command::new(env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "screen_tests::live_boat_saved_screen_snapshot_starts_and_resizes",
        ])
        .env_remove("BOAT_API_KEY")
        .env_remove("BOAT_SCREEN_SNAPSHOT")
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(101),
        "the live screen test must fail without BOAT_SCREEN_SNAPSHOT:\n{report}"
    );
    assert!(
        report.contains("BOAT_SCREEN_SNAPSHOT is required"),
        "expected the snapshot configuration error:\n{report}"
    );
}
