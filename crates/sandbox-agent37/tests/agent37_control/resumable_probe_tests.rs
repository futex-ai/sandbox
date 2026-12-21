//! Shared pause and resume probe with exact mutations and cleanup.

use sandbox_interface::conformance::exercise_resumable_lifecycle;
use serde_json::Value;

use super::support::{Fixture, INSTANCES};

#[tokio::test]
async fn shared_resumable_probe_cleans_up_both_lifetimes() {
    let fixture = Fixture::start().await;
    let result = exercise_resumable_lifecycle(&fixture.backend, &fixture.backend, "general").await;
    assert!(matches!(result, Ok(())), "{result:?}");
    assert_eq!(fixture.server.remaining_instances(), 0);
    let calls = fixture.server.requests();
    let mutations: Vec<_> = calls
        .iter()
        .filter(|call| call.method != "GET")
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect();
    assert_eq!(
        mutations,
        [
            ("POST", INSTANCES),
            ("POST", "/v1/instances/box0000001/sleep"),
            ("POST", "/v1/instances/box0000001/start"),
            ("POST", "/v1/instances/box0000001/exec"),
            ("POST", INSTANCES),
            ("DELETE", "/v1/instances/box0000002"),
            ("DELETE", "/v1/instances/box0000001"),
        ]
    );
    for call in calls
        .iter()
        .filter(|call| call.method == "POST" && call.path != INSTANCES)
    {
        if call.path.ends_with("/exec") {
            assert_eq!(call.body["command"], "true");
        } else {
            assert_eq!(call.body, Value::Null);
        }
    }
    assert!(fixture.pacer.waits().is_empty());
}
