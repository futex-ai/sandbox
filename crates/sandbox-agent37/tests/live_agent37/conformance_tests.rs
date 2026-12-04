//! Complete conformance over the live Agent37 control and exec planes.

use sandbox_interface::conformance::{BackendConformance, exercise_backend};

use super::{
    support::{LiveCase, LiveProfile, LiveStage, PROFILE, run_live},
    templates::SnapshotCleanup,
};

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_satisfies_the_shared_conformance_harness() {
    run_live(LiveProfile::General, async |case: &mut LiveCase| {
        case.track_conformance_snapshots().await?;
        let backend = &case.backend;
        exercise_backend(
            BackendConformance {
                lifecycle: case,
                resumable: backend,
                snapshots: backend,
                images: backend,
                processes: backend,
                files: backend,
                terminals: backend,
                ingress: backend,
            },
            PROFILE,
        )
        .await
        .stage("complete Agent37 backend conformance")?;
        case.snapshot = SnapshotCleanup::Deleted;
        Ok(())
    })
    .await;
}
