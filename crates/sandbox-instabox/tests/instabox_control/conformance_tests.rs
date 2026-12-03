//! Shared lifecycle probes over the fake InstaBox control API.

use std::time::Duration;

use sandbox_interface::{
    Error, ResourceKind, SandboxLifetime,
    conformance::{exercise_lifecycle, exercise_one_shot_lifetime, exercise_resumable_lifecycle},
};

use super::support::{fixture::Fixture, state::provider_error};

#[tokio::test]
async fn shared_resumable_probe_keeps_the_one_shot_path_read_only() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let result = exercise_resumable_lifecycle(&backend, &backend, "general").await;
    assert!(matches!(result, Ok(())), "{result:?}");
    let captured = fixture.captured();
    let transitions = captured
        .iter()
        .filter_map(|call| {
            let (machine, action) = call.path.rsplit_once('/')?;
            matches!(action, "suspend" | "resume").then_some((machine, action))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        transitions,
        [
            ("/v1/machines/m_aaaaaaaaaaaaaaaaaaaaaaaaab", "suspend"),
            ("/v1/machines/m_aaaaaaaaaaaaaaaaaaaaaaaaab", "resume"),
        ]
    );
    assert_eq!(fixture.machine_count(), 0);
}

#[tokio::test]
async fn shared_resumable_probe_cleans_up_both_machines_after_verification_failure() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    fixture.reply_once(
        "GET",
        "/v1/machines/m_aaaaaaaaaaaaaaaaaaaaaaaaac",
        provider_error(404, "not_found", false, None, None),
    );
    let result = exercise_resumable_lifecycle(&backend, &backend, "general").await;
    assert!(
        matches!(
            result,
            Err(Error::NotFound {
                resource: ResourceKind::Sandbox
            })
        ),
        "{result:?}"
    );
    assert_eq!(fixture.machine_count(), 0);
}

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
