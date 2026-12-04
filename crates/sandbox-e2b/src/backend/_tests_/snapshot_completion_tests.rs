//! E2B snapshot completion and source reconnect tests.

use std::sync::{Arc, Mutex};

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendSnapshotCreateOutcome, BackendSnapshotInventory,
    BackendSnapshotRecovery, OperationId, ProviderRef, SandboxSnapshots, SnapshotId,
};
use unimock::{MockFn, Unimock, matching};
use uuid::Uuid;

use crate::{ControlSnapshot, E2bControlApiMock, SnapshotNameFilter::Exact};

use super::backend_tests::{access, backend};

const OPERATION_NAME: &str = "849acbcc163935d31e8d3675-0123456789abcdef0123456789abcdef";

#[tokio::test]
async fn snapshot_create_and_recovery_keep_source_paused_for_a_reference_in_before() {
    let source = ProviderRef::new("source");
    let calls = Arc::new(Mutex::new(Vec::new()));
    let control = Unimock::new((
        E2bControlApiMock::create_snapshot
            .next_call(matching!(
                "source",
                "849acbcc163935d31e8d3675-0123456789abcdef0123456789abcdef"
            ))
            .answers_arc({
                let calls = calls.clone();
                Arc::new(move |_, _, _| {
                    calls.lock().unwrap().push("create");
                    Ok(ControlSnapshot {
                        snapshot_id: "snapshot-created".to_owned(),
                    })
                })
            }),
        E2bControlApiMock::connect_sandbox
            .each_call(matching!("source"))
            .answers_arc({
                let calls = calls.clone();
                Arc::new(move |_, _| {
                    calls.lock().unwrap().push("connect");
                    Ok(access("source"))
                })
            }),
        E2bControlApiMock::list_snapshots
            .next_call(matching!("source", Exact(OPERATION_NAME)))
            .answers_arc({
                let calls = calls.clone();
                Arc::new(move |_, _, _| {
                    calls.lock().unwrap().push("list");
                    Ok(vec![ControlSnapshot {
                        snapshot_id: "snapshot-created".to_owned(),
                    }])
                })
            }),
    ))
    .no_verify_in_drop();
    let backend = backend(control, Unimock::new(()));
    let mut request = snapshot_request(source);
    request.before.snapshots = vec![ProviderRef::new("snapshot-created")];

    let created = backend
        .create_snapshot(request.clone())
        .await
        .expect("snapshot create");
    let calls_after_create = calls.lock().unwrap().clone();
    let recovered = backend
        .recover_snapshot_create(request)
        .await
        .expect("snapshot recovery");

    assert_eq!(recovered, BackendSnapshotRecovery::ReconciliationRequired);
    assert_eq!(
        (created, calls_after_create.as_slice()),
        (
            BackendSnapshotCreateOutcome::DeliveryAmbiguous,
            ["create"].as_slice()
        )
    );
    assert_eq!(*calls.lock().unwrap(), ["create", "list"]);
}

#[tokio::test]
async fn snapshot_recovery_keeps_the_source_paused_without_one_candidate() {
    let control = Unimock::new((
        E2bControlApiMock::list_snapshots
            .next_call(matching!("source", Exact(OPERATION_NAME)))
            .returns(Ok(Vec::new())),
        E2bControlApiMock::list_snapshots
            .next_call(matching!("source", Exact(OPERATION_NAME)))
            .returns(Ok(vec![
                ControlSnapshot {
                    snapshot_id: "one".to_owned(),
                },
                ControlSnapshot {
                    snapshot_id: "two".to_owned(),
                },
            ])),
    ));
    let backend = backend(control, Unimock::new(()));

    let zero = backend
        .recover_snapshot_create(snapshot_request(ProviderRef::new("source")))
        .await
        .expect("zero candidate recovery");
    let multiple = backend
        .recover_snapshot_create(snapshot_request(ProviderRef::new("source")))
        .await
        .expect("multiple candidate recovery");

    assert_eq!(zero, BackendSnapshotRecovery::InProgress);
    assert_eq!(multiple, BackendSnapshotRecovery::ReconciliationRequired);
}

fn snapshot_request(source_provider_ref: ProviderRef) -> BackendCreateSnapshotRequest {
    BackendCreateSnapshotRequest {
        snapshot_id: SnapshotId::new(),
        operation_id: OperationId::from_uuid(Uuid::from_u128(
            0x01234567_89ab_cdef_0123_456789abcdef,
        )),
        source_provider_ref,
        correlation_name: "sandbox-operation".to_owned(),
        before: BackendSnapshotInventory::default(),
    }
}
