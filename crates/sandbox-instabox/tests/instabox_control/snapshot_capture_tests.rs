//! Single-dispatch snapshot requests, acknowledgments, and validation.

use sandbox_instabox::InstaboxAdapterError;
use sandbox_interface::{
    BackendSnapshotCreateOutcome, BackendSnapshotRecovery, Error, ProviderRef, ResourceKind,
    SandboxConsumer, SandboxSnapshots, SnapshotState,
};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    requests::{CAPTURE_NAME, OTHER_ID, SNAPSHOT_OPERATION_KEY, snapshot_request},
    resumable::MACHINE_PATH,
    snapshots::{
        CAPTURED_SNAPSHOT_ID, OTHER_SNAPSHOT_OPERATION_MARKER, SNAPSHOT_CREATE_PATH,
        SNAPSHOT_LIST_PATH, SNAPSHOT_OPERATION_MARKER, snapshot_with_description,
    },
    state::{MACHINE_ID, SNAPSHOT_ID, machine},
    wire::{Body, Reply},
};

#[tokio::test]
async fn live_capture_dispatches_once_with_exact_name_and_durable_key() {
    let fixture = Fixture::start().await;
    let result = fixture.backend().create_snapshot(snapshot_request()).await;
    assert!(
        matches!(result, Ok(BackendSnapshotCreateOutcome::InProgress)),
        "{result:?}"
    );
    let calls = fixture.captured();
    assert_eq!(
        calls
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [("GET", MACHINE_PATH), ("POST", SNAPSHOT_CREATE_PATH),]
    );
    assert_eq!(calls[1].headers["idempotency-key"], SNAPSHOT_OPERATION_KEY);
    assert_eq!(
        calls[1].body,
        json!({"name": "Capture.fixture_v1", "description": SNAPSHOT_OPERATION_MARKER})
    );
    assert_eq!(fixture.machine(MACHINE_ID)["state"], "running");
    assert_eq!(fixture.snapshot_count(), 1);
}

#[tokio::test]
async fn stopped_source_create_returns_the_ready_snapshot_id() {
    let fixture = Fixture::start().await;
    let mut row = fixture.machine(MACHINE_ID);
    row["state"] = json!("stopped");
    row["runtime"]["ready"] = json!(false);
    fixture.put_machine(row);
    let result = fixture.backend().create_snapshot(snapshot_request()).await;
    assert!(
        matches!(result, Ok(BackendSnapshotCreateOutcome::Created(ref saved))
        if saved.provider_ref.as_str() == CAPTURED_SNAPSHOT_ID && saved.state == SnapshotState::Ready),
        "{result:?}"
    );
}

#[tokio::test]
async fn snapshot_create_rejects_mismatched_acknowledgment_identity() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let marker = Some(SNAPSHOT_OPERATION_MARKER);
    let mut mismatches = Vec::new();
    for (id, name, source, description) in [
        (SNAPSHOT_ID, "another-name", MACHINE_ID, marker),
        (SNAPSHOT_ID, CAPTURE_NAME, OTHER_ID, marker),
        ("bad-snapshot-id", CAPTURE_NAME, MACHINE_ID, marker),
        (SNAPSHOT_ID, CAPTURE_NAME, MACHINE_ID, None),
        (
            SNAPSHOT_ID,
            CAPTURE_NAME,
            MACHINE_ID,
            Some(OTHER_SNAPSHOT_OPERATION_MARKER),
        ),
    ] {
        fixture.reply_once(
            "POST",
            SNAPSHOT_CREATE_PATH,
            Reply::json(
                201,
                snapshot_with_description(id, name, source, "ready", description),
            ),
        );
        let result = backend.create_snapshot(snapshot_request()).await;
        if !matches!(result, Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous)) {
            mismatches.push(format!("{id} {name} {source} {description:?}: {result:?}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    assert_eq!(fixture.snapshot_count(), 0);
}

#[tokio::test]
async fn duplicate_snapshot_name_is_ambiguous_without_another_post() {
    let fixture = Fixture::start().await;
    fixture.put_snapshot(snapshot_with_description(
        SNAPSHOT_ID,
        CAPTURE_NAME,
        MACHINE_ID,
        "ready",
        Some(OTHER_SNAPSHOT_OPERATION_MARKER),
    ));
    let backend = fixture.backend();
    let result = backend.create_snapshot(snapshot_request()).await;
    assert!(
        matches!(result, Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous)),
        "{result:?}"
    );
    let recovered = backend.recover_snapshot_create(snapshot_request()).await;
    assert!(
        matches!(
            recovered,
            Ok(BackendSnapshotRecovery::ReconciliationRequired)
        ),
        "{recovered:?}"
    );
    let calls = fixture.captured();
    assert_eq!(
        calls
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("GET", MACHINE_PATH),
            ("POST", SNAPSHOT_CREATE_PATH),
            ("GET", SNAPSHOT_LIST_PATH),
        ]
    );
    assert_eq!(fixture.snapshot_count(), 1);
}

#[tokio::test]
async fn lost_snapshot_create_reply_recovers_by_reading_only() {
    let fixture = Fixture::start().await;
    fixture.replace_post_reply(
        SNAPSHOT_CREATE_PATH,
        Reply {
            status: 202,
            headers: Vec::new(),
            body: Body::Incomplete {
                declared_length: 20,
                prefix: b"{".to_vec(),
                stalled: None,
            },
        },
    );
    let backend = fixture.backend();
    let result = backend.create_snapshot(snapshot_request()).await;
    assert!(
        matches!(result, Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous)),
        "{result:?}"
    );
    let recovered = backend.recover_snapshot_create(snapshot_request()).await;
    assert!(
        matches!(recovered, Ok(BackendSnapshotRecovery::Recovered(ref saved))
        if saved.provider_ref.as_str() == CAPTURED_SNAPSHOT_ID && saved.state == SnapshotState::Ready),
        "{recovered:?}"
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("GET", MACHINE_PATH),
            ("POST", SNAPSHOT_CREATE_PATH),
            ("GET", SNAPSHOT_LIST_PATH),
        ]
    );
}

#[tokio::test]
async fn snapshot_capture_refuses_nonempty_inventory_before_dispatch() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let mut request = snapshot_request();
    request.before.snapshots.push(ProviderRef::new(SNAPSHOT_ID));
    let result = backend.create_snapshot(request.clone()).await;
    assert!(
        matches!(
            result,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ),
        "{result:?}"
    );
    let recovered = backend.recover_snapshot_create(request).await;
    assert!(
        matches!(
            recovered,
            Ok(BackendSnapshotRecovery::ReconciliationRequired)
        ),
        "{recovered:?}"
    );
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn browser_source_cannot_capture_a_snapshot() {
    let fixture = Fixture::start().await;
    fixture.put_machine(machine(
        MACHINE_ID,
        "browser-machine",
        json!({"sandbox.consumer": "browser"}),
    ));
    let result = fixture.backend().create_snapshot(snapshot_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::RuntimeConsumerRequired {
                resource: ResourceKind::Snapshot,
                consumer: SandboxConsumer::Browser,
            })
        ),
        "{result:?}"
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [("GET", MACHINE_PATH),]
    );
}

#[tokio::test]
async fn snapshot_identity_inputs_are_validated_before_http() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    for (source, name) in [
        ("", CAPTURE_NAME),
        ("../invalid", CAPTURE_NAME),
        (MACHINE_ID, ""),
        (MACHINE_ID, "bad/name"),
        (MACHINE_ID, ".starts-with-dot"),
        (MACHINE_ID, "sn_reserved"),
        (MACHINE_ID, "im_reserved"),
        (MACHINE_ID, &"a".repeat(129)),
    ] {
        let mut request = snapshot_request();
        request.source_provider_ref = ProviderRef::new(source);
        request.correlation_name = name.to_owned();
        let result = backend
            .snapshot_inventory(request.source_provider_ref.clone(), name.to_owned())
            .await;
        assert!(
            invalid_input(result.as_ref().err()),
            "{source} {name}: {result:?}"
        );
        let result = backend.create_snapshot(request.clone()).await;
        assert!(
            invalid_input(result.as_ref().err()),
            "{source} {name}: {result:?}"
        );
        let result = backend.recover_snapshot_create(request).await;
        assert!(
            invalid_input(result.as_ref().err()),
            "{source} {name}: {result:?}"
        );
    }
    assert!(fixture.captured().is_empty());
}

fn invalid_input(error: Option<&Error>) -> bool {
    matches!(error, Some(Error::Internal(error))
        if matches!(error.source_ref().downcast_ref::<InstaboxAdapterError>(), Some(InstaboxAdapterError::InvalidRequest)))
}
