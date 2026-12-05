//! Independent lifecycle conformance probes on the HTTPS control plane.

use sandbox_interface::{
    SandboxLifetime,
    conformance::{exercise_lifecycle, exercise_one_shot_lifetime},
};

use super::support::{Fixture, INSTANCES};

#[tokio::test]
async fn shared_lifecycle_probe_creates_recovers_inspects_and_deletes() {
    let fixture = Fixture::start().await;
    let result =
        exercise_lifecycle(&fixture.backend, "general", SandboxLifetime::IdleAutoPause).await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fixture.server.remaining_instances(), 0);
    let calls = fixture.server.requests();
    let routes: Vec<_> = calls
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect();
    assert_eq!(
        routes,
        [
            ("GET", INSTANCES),
            ("POST", INSTANCES),
            ("GET", INSTANCES),
            ("GET", "/v1/instances/box0000001"),
            ("DELETE", "/v1/instances/box0000001"),
            ("DELETE", "/v1/instances/box0000001"),
        ]
    );
}

#[tokio::test]
async fn shared_one_shot_probe_recovers_and_cleans_up_its_instance() {
    let fixture = Fixture::start().await;
    let result = exercise_one_shot_lifetime(&fixture.backend, "general").await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fixture.server.remaining_instances(), 0);
    let calls = fixture.server.requests();
    let routes: Vec<_> = calls
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect();
    assert_eq!(
        routes,
        [
            ("POST", INSTANCES),
            ("GET", INSTANCES),
            ("DELETE", "/v1/instances/box0000001"),
            ("DELETE", "/v1/instances/box0000001"),
        ]
    );
    assert_eq!(calls[0].body["metadata"]["sandbox_one_shot_seconds"], "60");
    assert_eq!(calls[0].body["auto_delete_seconds"], 3600);
}
