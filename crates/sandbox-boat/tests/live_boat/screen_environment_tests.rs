//! The opt-in screen test requires a saved snapshot before provider setup.

use std::{env, process::Command};

#[test]
fn live_screen_without_a_snapshot_reports_a_configuration_error() {
    let output = Command::new(env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "--no-capture",
            "screen_tests::live_boat_saved_screen_snapshot_starts_and_resizes",
        ])
        .env_remove("BOAT_API_KEY")
        .env_remove("BOAT_SCREEN_SNAPSHOT")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(101),
        "the live screen test must fail without BOAT_SCREEN_SNAPSHOT\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stderr.contains("BOAT_SCREEN_SNAPSHOT is required"),
        "expected the snapshot configuration error\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
