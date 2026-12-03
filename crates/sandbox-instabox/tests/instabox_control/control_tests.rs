//! Typed machine, operation, and error reads over the production client.

use std::sync::Arc;

use sandbox_instabox::{
    InstaboxAdapterError,
    control::{
        api::InstaboxControlApi,
        client::ReqwestInstaboxControlApi,
        machine::MachineState,
        operation::{OperationKind, OperationState},
        payload::InstaboxProviderError,
    },
    transport::{
        http::{InstaboxHttpTransport, ReqwestInstaboxHttpTransport},
        request::{InstaboxHttpRequest, InstaboxRoute},
    },
};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    state::{MACHINE_ID, MACHINE_NAME, OPERATION_ID, SNAPSHOT_ID},
    wire::Reply,
};

#[tokio::test]
async fn machine_reads_use_the_fixed_prefix_and_configured_origin() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    let by_id = control.get_machine(MACHINE_ID).await;
    let by_name = control.get_machine(MACHINE_NAME).await;
    let captured = fixture.captured();
    assert_eq!(captured.len(), 2);
    assert_eq!(
        captured[0].path,
        "/v1/machines/m_abcdefghijklmnopqrstuvwxyz"
    );
    assert_eq!(captured[1].path, "/v1/machines/fixture-machine");
    for request in captured {
        assert_eq!(request.method, "GET");
        assert_eq!(
            request.headers["host"],
            fixture.origin.strip_prefix("https://").unwrap()
        );
        assert_eq!(
            request.headers.get("x-api-key").map(String::as_str),
            Some("fixture-key")
        );
        assert_eq!(
            request.headers["user-agent"],
            concat!("sandbox-instabox/", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(request.headers.get("authorization"), None);
    }
    let by_id = by_id.unwrap();
    assert_eq!(by_id, by_name.unwrap());
    assert_eq!(by_id.id, "m_abcdefghijklmnopqrstuvwxyz");
    assert_eq!(by_id.name, "fixture-machine");
    assert_eq!(by_id.state, MachineState::Running);
    assert_eq!(by_id.metadata["sandbox.deployment"], "fixture-deployment");
    assert_eq!(by_id.spec.vcpus, 4);
    assert_eq!(by_id.spec.mem_mib, 8192);
    assert_eq!(by_id.spec.persistent_disk_gib, 20);
    assert!(by_id.runtime.ready);
    assert_eq!(by_id.runtime.processes_preserved, Some(false));
    assert_eq!(by_id.network_policy, None);
    assert!(!by_id.vault);
    assert_eq!(by_id.snapshot.unwrap().id, "sn_abcdefghijklmnopqrstuvwxyz");
    assert_eq!(by_id.guest_user, "user");
}

#[tokio::test]
async fn operation_reads_encode_whole_second_waits_and_decode_progress() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    let immediate = control.get_operation(OPERATION_ID, 0).await;
    let waited = control.get_operation(OPERATION_ID, 30).await;
    let captured = fixture.captured();
    assert_eq!(captured.len(), 2);
    assert_eq!(
        captured[0].path,
        "/v1/operations/op_fixture-operation?wait=0"
    );
    assert_eq!(
        captured[1].path,
        "/v1/operations/op_fixture-operation?wait=30"
    );
    let waited = waited.unwrap();
    assert_eq!(waited, immediate.unwrap());
    assert_eq!(waited.id, "op_fixture-operation");
    assert_eq!(waited.machine_id, "m_abcdefghijklmnopqrstuvwxyz");
    assert_eq!(waited.kind, OperationKind::Create);
    assert_eq!(waited.state, OperationState::Succeeded);
    assert_eq!(waited.error, None);
    assert_eq!(waited.machine.unwrap().id, "m_abcdefghijklmnopqrstuvwxyz");
}

#[tokio::test]
async fn failed_operation_keeps_structured_failure_fields() {
    let fixture = Fixture::start().await;
    fixture.reply_once(
        "GET",
        "/v1/operations/op_fixture-operation?wait=0",
        Reply::json(
            200,
            json!({
                "id": OPERATION_ID,
                "machineId": MACHINE_ID,
                "type": "create",
                "state": "failed",
                "error": {
                    "code": "no_capacity",
                    "message": "private-operation-message",
                    "requestId": "fixture-request",
                    "retryable": true,
                    "retryAfterSeconds": 60,
                    "operationId": null,
                },
                "createdAt": "2026-12-01T12:00:00Z",
                "updatedAt": "2026-12-01T12:00:01Z",
            }),
        ),
    );
    let operation = fixture
        .control(Default::default())
        .get_operation(OPERATION_ID, 0)
        .await
        .unwrap();
    assert_eq!(operation.state, OperationState::Failed);
    assert_eq!(
        operation.error.as_ref().map(|error| error.code.as_str()),
        Some("no_capacity")
    );
    let error = operation.error.unwrap();
    assert!(error.retryable);
    assert_eq!(error.retry_after_seconds, Some(60));
    assert!(!format!("{error:?}").contains("private-operation-message"));
}

#[tokio::test]
async fn machine_reads_report_missing_resources_and_invalid_keys_as_typed_errors() {
    let fixture = Fixture::start().await;
    let missing = fixture
        .control(Default::default())
        .get_machine("absent-machine")
        .await;
    assert!(
        matches!(missing, Err(InstaboxAdapterError::NotFound)),
        "{missing:?}"
    );

    let wrong_key = ReqwestInstaboxHttpTransport::with_settings(
        fixture.config("wrong-fixture-key"),
        Default::default(),
        Some(&fixture.ca),
    )
    .unwrap();
    let control = ReqwestInstaboxControlApi::with_transport(Arc::new(wrong_key));
    let denied = control.get_machine(MACHINE_ID).await;
    assert!(
        matches!(denied, Err(InstaboxAdapterError::Unauthorized)),
        "{denied:?}"
    );
}

#[tokio::test]
async fn invalid_success_payload_returns_invalid_response() {
    let fixture = Fixture::start().await;
    fixture.reply_once(
        "GET",
        "/v1/machines/fixture-machine",
        Reply::json(200, json!({"id": MACHINE_ID})),
    );
    let result = fixture
        .control(Default::default())
        .get_machine(MACHINE_NAME)
        .await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::InvalidResponse)),
        "{result:?}"
    );
}

#[tokio::test]
async fn decoded_values_debug_hides_names_ids_and_metadata() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    let machine = control.get_machine(MACHINE_ID).await.unwrap();
    let operation = control.get_operation(OPERATION_ID, 0).await.unwrap();
    let debug = format!(
        "{machine:?} {operation:?} {:?}",
        machine.snapshot.as_ref().unwrap()
    );
    for private in [
        MACHINE_ID,
        MACHINE_NAME,
        OPERATION_ID,
        SNAPSHOT_ID,
        "sandbox.deployment",
        "fixture-deployment",
        "fixture-key",
    ] {
        assert!(!debug.contains(private), "decoded data exposed {private}");
    }
}

#[tokio::test]
async fn error_envelope_keeps_machine_readable_fields_and_retry_header() {
    let fixture = Fixture::start().await;
    let mut reply = Reply::json(
        409,
        json!({"error": {
            "code": "operation_conflict",
            "message": "private-provider-message",
            "requestId": "private-request-id",
            "retryable": true,
            "reason": "source_host_full",
            "retryAfterSeconds": 12,
            "operationId": "op_private-conflict",
        }}),
    );
    reply
        .headers
        .push(("Retry-After".to_owned(), "15".to_owned()));
    fixture.reply_once("GET", "/v1/me", reply);
    let response = fixture
        .transport(Default::default())
        .send(InstaboxHttpRequest::get(InstaboxRoute::Me))
        .await
        .unwrap();
    assert_eq!(response.status, 409);
    assert_eq!(response.retry_after.as_deref(), Some("15"));
    let error = InstaboxProviderError::from_envelope(&response.body);
    assert!(error.is_some(), "valid envelope produced {error:?}");
    let error = error.unwrap();
    assert_eq!(error.code, "operation_conflict");
    assert!(error.retryable);
    assert_eq!(error.reason.as_deref(), Some("source_host_full"));
    assert_eq!(error.retry_after_seconds, Some(12));
    assert_eq!(error.operation_id.as_deref(), Some("op_private-conflict"));
    let debug = format!("{response:?} {error:?}");
    for private in [
        "private-provider-message",
        "private-request-id",
        "op_private-conflict",
    ] {
        assert!(
            !debug.contains(private),
            "error diagnostics exposed {private}"
        );
    }
}

#[test]
fn invalid_error_envelope_has_no_code() {
    for body in [
        "not json",
        r#"{"code":"bad_request"}"#,
        r#"{"error":{"code":"bad_request","retryable":"no"}}"#,
    ] {
        assert_eq!(
            InstaboxProviderError::from_envelope(body.as_bytes()),
            None,
            "{body}"
        );
    }
}
