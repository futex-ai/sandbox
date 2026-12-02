//! Shared snapshot probe with capture, recover-only reads, and cleanup.

use sandbox_interface::{SandboxLifecycle, SandboxLifetime, conformance::exercise_snapshots};

use super::{
    snapshot_fixture::{CAPTURE, SOURCE},
    support::{Fixture, INSTANCES, assertions::assert_requests, create_request},
};

#[tokio::test]
async fn shared_snapshot_probe_recovers_a_ready_capture_and_deletes_its_template() {
    let fixture = Fixture::start().await;
    let source = fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::IdleAutoPause))
        .await
        .unwrap();
    let result = exercise_snapshots(&fixture.backend, source.provider_ref).await;
    assert!(matches!(result, Ok(())), "{result:?}");
    assert_eq!(fixture.server.remaining_templates(), 0);
    assert_eq!(fixture.server.remaining_instances(), 1);
    let calls = fixture.server.requests();
    let name = calls[4].body["name"].as_str().unwrap();
    let route = format!("/v1/templates/{name}");
    assert_requests(
        &fixture,
        &[
            ("POST", INSTANCES),
            ("GET", &route),
            ("GET", &route),
            ("GET", SOURCE),
            ("POST", CAPTURE),
            ("GET", &route),
            ("GET", &route),
            ("GET", &route),
            ("DELETE", &route),
        ],
    );
}
