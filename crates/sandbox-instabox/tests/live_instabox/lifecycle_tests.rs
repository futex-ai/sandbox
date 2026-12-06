//! Shared lifecycle probes with a separate deployment for each lifetime.

use sandbox_interface::{
    SandboxLifetime,
    conformance::{exercise_lifecycle, exercise_one_shot_lifetime},
};

use super::support::{LiveStage, PROFILE, run_live};

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_lifecycle_and_one_shot_probes_clean_up() {
    run_live("InstaBox lifecycle conformance", async |case| {
        exercise_lifecycle(case, PROFILE, SandboxLifetime::IdleAutoPause)
            .await
            .stage("shared lifecycle probe")
    })
    .await;
    run_live("InstaBox one-shot conformance", async |case| {
        exercise_one_shot_lifetime(case, PROFILE)
            .await
            .stage("shared one-shot probe")
    })
    .await;
}
