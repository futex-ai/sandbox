//! Screen conformance on a caller-supplied saved snapshot.

use std::env;

use sandbox_interface::{ProviderRef, SandboxLifetime, exercise_screens};

use super::support::{LiveStage, PROFILE, run_live};

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and INSTABOX_SCREEN_SNAPSHOT and incurs live provider usage"]
async fn live_instabox_saved_screen_snapshot_starts_and_resizes() {
    let snapshot = match env::var("INSTABOX_SCREEN_SNAPSHOT") {
        Ok(snapshot) => snapshot,
        Err(env::VarError::NotPresent) => {
            panic!("INSTABOX_SCREEN_SNAPSHOT is required for the live screen test")
        }
        Err(env::VarError::NotUnicode(_)) => panic!("INSTABOX_SCREEN_SNAPSHOT must be valid UTF-8"),
    };
    assert!(
        !snapshot.trim().is_empty(),
        "INSTABOX_SCREEN_SNAPSHOT must name a saved snapshot"
    );
    run_live("InstaBox screens", async move |case| {
        exercise_screens(
            case,
            &case.backend,
            PROFILE,
            SandboxLifetime::IdleAutoPause,
            Some(ProviderRef::new(snapshot)),
        )
        .await
        .stage("ensure and resize InstaBox screen stack")
    })
    .await;
}
