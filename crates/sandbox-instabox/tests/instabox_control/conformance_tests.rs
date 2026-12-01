//! Shared lifecycle probes over the fake InstaBox control API.

use std::time::Duration;

use sandbox_interface::{
    SandboxLifetime,
    conformance::{exercise_lifecycle, exercise_one_shot_lifetime},
};

use super::support::fixture::Fixture;

#[tokio::test]
async fn shared_lifecycle_probe_recovers_and_cleans_up_both_lifetimes() {
    for lifetime in [
        SandboxLifetime::IdleAutoPause,
        SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        },
    ] {
        let fixture = Fixture::empty().await;
        let backend = fixture.backend();
        let result = exercise_lifecycle(&backend, "general", lifetime).await;
        assert!(matches!(result, Ok(())), "{lifetime:?}: {result:?}");
        assert_eq!(fixture.machine_count(), 0);
    }
}

#[tokio::test]
async fn shared_one_shot_probe_uses_sixty_seconds_and_leaves_no_machine() {
    let fixture = Fixture::empty().await;
    let result = exercise_one_shot_lifetime(&fixture.backend(), "general").await;
    assert!(matches!(result, Ok(())), "{result:?}");
    let requests = fixture.captured();
    assert_eq!(requests[0].body["deleteAfterSeconds"], 60);
    assert_eq!(fixture.machine_count(), 0);
}
