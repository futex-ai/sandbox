//! Opt-in screen conformance against a supplied saved snapshot.

use std::env;

use sandbox_interface::{ProviderRef, SandboxLifetime, exercise_screens};

use super::support::{LiveCase, LiveStage, PROFILE, run_live};

#[tokio::test]
#[ignore = "requires BOAT_API_KEY, BOAT_SCREEN_SNAPSHOT, and live provider usage"]
async fn live_boat_saved_screen_snapshot_starts_and_resizes() {
    let snapshot = match env::var("BOAT_SCREEN_SNAPSHOT") {
        Ok(snapshot) => snapshot,
        Err(env::VarError::NotPresent) => {
            eprintln!("SKIP Boat screens: BOAT_SCREEN_SNAPSHOT is unset");
            return;
        }
        Err(env::VarError::NotUnicode(_)) => panic!("BOAT_SCREEN_SNAPSHOT must be valid UTF-8"),
    };
    assert!(
        !snapshot.trim().is_empty(),
        "BOAT_SCREEN_SNAPSHOT must name a saved snapshot"
    );
    run_live("Boat screens", async move |case: &mut LiveCase| {
        exercise_screens(
            case,
            &case.backend,
            PROFILE,
            SandboxLifetime::IdleAutoPause,
            Some(ProviderRef::new(snapshot)),
        )
        .await
        .stage("ensure and resize Boat screen stack")
    })
    .await;
}
