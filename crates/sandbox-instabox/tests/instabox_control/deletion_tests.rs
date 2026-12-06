//! Delete confirmation, conflicts, and operation acknowledgment.

use sandbox_interface::{Error, ProviderRef, SandboxLifecycle};
use uuid::Uuid;

use super::support::{
    fixture::Fixture,
    requests::{CREATED_ID, OTHER_ID},
    state::{machine, operation, provider_error},
    wire::Reply,
};
use serde_json::json;

const DELETE_PATH: &str = "/v1/machines/m_aaaaaaaaaaaaaaaaaaaaaaaaab";

#[tokio::test]
async fn destroy_confirms_exact_target_and_waits_for_success_then_accepts_absence() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(machine(CREATED_ID, "delete-me", json!({})));
    let backend = fixture.backend();
    let target = ProviderRef::new(CREATED_ID);
    let deleted = backend.destroy_sandbox(target.clone()).await;
    assert!(matches!(deleted, Ok(())), "{deleted:?}");
    let again = backend.destroy_sandbox(target).await;
    assert!(matches!(again, Ok(())), "{again:?}");
    let requests = fixture.captured();
    let calls = requests
        .iter()
        .map(|row| (row.method.as_str(), row.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            ("DELETE", DELETE_PATH),
            ("GET", "/v1/operations/op_fixture-delete-1?wait=30"),
            ("DELETE", DELETE_PATH),
        ]
    );
    assert_eq!(
        requests[0].headers["x-confirm-delete"],
        "m_aaaaaaaaaaaaaaaaaaaaaaaaab"
    );
    assert_eq!(
        requests[2].headers["x-confirm-delete"],
        "m_aaaaaaaaaaaaaaaaaaaaaaaaab"
    );
    assert!(
        matches!(requests[0].headers["idempotency-key"].parse::<Uuid>(), Ok(key) if key.get_version_num() == 4)
    );
    assert_ne!(
        requests[0].headers["idempotency-key"],
        requests[2].headers["idempotency-key"]
    );
    assert_eq!(fixture.machine_count(), 0);
}

#[tokio::test]
async fn conflicting_operation_is_polled_to_terminal_before_a_fresh_delete() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(machine(CREATED_ID, "delete-me", json!({})));
    fixture.reply_once(
        "DELETE",
        DELETE_PATH,
        provider_error(409, "operation_conflict", false, None, Some("op_active")),
    );
    fixture.script_operation(
        "op_active",
        [
            operation("op_active", CREATED_ID, "create", "running"),
            operation("op_active", CREATED_ID, "create", "succeeded"),
        ],
    );
    let result = fixture
        .backend()
        .destroy_sandbox(ProviderRef::new(CREATED_ID))
        .await;
    assert!(matches!(result, Ok(())), "{result:?}");
    let requests = fixture.captured();
    let calls = requests
        .iter()
        .map(|row| (row.method.as_str(), row.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            ("DELETE", DELETE_PATH),
            ("GET", "/v1/operations/op_active?wait=30"),
            ("GET", "/v1/operations/op_active?wait=30"),
            ("DELETE", DELETE_PATH),
            ("GET", "/v1/operations/op_fixture-delete-1?wait=30"),
        ]
    );
    assert_ne!(
        requests[0].headers["idempotency-key"],
        requests[3].headers["idempotency-key"]
    );
    assert_eq!(fixture.machine_count(), 0);
}

#[tokio::test]
async fn delete_operation_failure_or_wrong_machine_returns_unavailable() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(machine(CREATED_ID, "retained-machine", json!({})));
    let backend = fixture.backend();
    for (machine_id, state) in [(CREATED_ID, "failed"), (OTHER_ID, "succeeded")] {
        fixture.reply_once(
            "DELETE",
            DELETE_PATH,
            Reply::json(202, operation("op_delete", CREATED_ID, "delete", "running")),
        );
        fixture.script_operation(
            "op_delete",
            [operation("op_delete", machine_id, "delete", state)],
        );
        let result = backend.destroy_sandbox(ProviderRef::new(CREATED_ID)).await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{state}: {result:?}"
        );
    }
    assert_eq!(fixture.machine_count(), 1);
}
