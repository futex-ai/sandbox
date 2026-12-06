//! Recovery of snapshot restores, including a lost create reply.

use sandbox_interface::{
    BackendCreateSandboxRequest, BackendSandbox, Error, ProviderRef, SandboxLifecycle, SandboxState,
};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    requests::{CREATED_ID, RECOVERY_LIST_PATH, create_request},
    snapshots::snapshot,
    state::{MACHINE_ID, SNAPSHOT_ID},
    wire::{Body, Reply},
};

#[tokio::test]
async fn recovery_after_a_lost_restore_reply_reports_a_stopped_machine_by_its_operation() {
    let fixture = Fixture::empty().await;
    let request = restore_request(&fixture);
    fixture.replace_create_reply(Reply {
        status: 202,
        headers: Vec::new(),
        body: Body::Incomplete {
            declared_length: 22,
            prefix: b"{".to_vec(),
            stalled: None,
        },
    });
    let backend = fixture.backend();
    let created = backend.create_sandbox(request.clone()).await;
    assert!(
        matches!(created, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{created:?}"
    );
    let mut stopped = fixture.machine(CREATED_ID);
    stopped["state"] = json!("stopped");
    stopped["desiredState"] = json!("running");
    for (operation, state) in [
        (json!("op_fixture-active"), SandboxState::Creating),
        (json!(null), SandboxState::Failed),
    ] {
        stopped["operationId"] = operation.clone();
        fixture.put_machine(stopped.clone());
        let recovered = backend.recover_sandbox_create(request.clone()).await;
        let expected = BackendSandbox {
            provider_ref: ProviderRef::new(CREATED_ID),
            state,
        };
        assert!(
            matches!(recovered, Ok(Some(ref sandbox)) if sandbox == &expected),
            "operationId {operation}: {recovered:?}"
        );
    }
    let creates = fixture
        .captured()
        .iter()
        .filter(|row| row.method == "POST" && row.path == "/v1/machines")
        .count();
    assert_eq!(creates, 1);
    assert_eq!(fixture.machine_count(), 1);
}

#[tokio::test]
async fn recovery_refuses_a_different_reported_snapshot_source() {
    let (fixture, request) = with_restored_machine().await;
    let mut conflict = fixture.machine(CREATED_ID);
    conflict["snapshot"]["id"] = json!("sn_aaaaaaaaaaaaaaaaaaaaaaaaac");
    fixture.reply_once(
        "GET",
        RECOVERY_LIST_PATH,
        Reply::json(200, json!({"machines": [conflict], "nextCursor": null})),
    );
    let result = fixture.backend().recover_sandbox_create(request).await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

#[tokio::test]
async fn recovery_refuses_a_restore_with_no_reported_snapshot_source() {
    let (fixture, request) = with_restored_machine().await;
    let mut conflict = fixture.machine(CREATED_ID);
    conflict.as_object_mut().unwrap().remove("snapshot");
    fixture.put_machine(conflict);
    let result = fixture.backend().recover_sandbox_create(request).await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

#[tokio::test]
async fn recovery_can_retry_when_the_reported_snapshot_id_is_malformed() {
    let (fixture, request) = with_restored_machine().await;
    let mut malformed = fixture.machine(CREATED_ID);
    malformed["snapshot"]["id"] = json!("sn_too-short");
    fixture.put_machine(malformed);
    let result = fixture.backend().recover_sandbox_create(request).await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{result:?}"
    );
}

async fn with_restored_machine() -> (Fixture, BackendCreateSandboxRequest) {
    let fixture = Fixture::empty().await;
    let request = restore_request(&fixture);
    let result = fixture.backend().create_sandbox(request.clone()).await;
    assert!(
        matches!(result, Ok(ref sandbox) if sandbox.provider_ref.as_str() == CREATED_ID),
        "{result:?}"
    );
    (fixture, request)
}

fn restore_request(fixture: &Fixture) -> BackendCreateSandboxRequest {
    fixture.put_snapshot(snapshot(SNAPSHOT_ID, "saved-template", MACHINE_ID, "ready"));
    let mut request = create_request();
    request.snapshot_provider_ref = Some(ProviderRef::new(SNAPSHOT_ID));
    request
}
