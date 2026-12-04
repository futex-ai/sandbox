//! Screen stack conformance against a supplied workspace template.

use sandbox_interface::{SandboxLifetime, exercise_screens};

use super::support::{LiveCase, LiveProfile, LiveStage, SCREEN_PROFILE, run_live};

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY, AGENT37_TEMPLATE, and AGENT37_SCREEN_TEMPLATE and incurs live provider usage"]
async fn live_agent37_screen_template_starts_and_resizes() {
    run_live(LiveProfile::Screen, async |case: &mut LiveCase| {
        exercise_screens(
            case,
            &case.backend,
            SCREEN_PROFILE,
            SandboxLifetime::IdleAutoPause,
            None,
        )
        .await
        .stage("ensure and resize the Agent37 screen stack")
    })
    .await;
}
