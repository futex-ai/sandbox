//! Recovery waits for the saved snapshot named by its own operation.

use sandbox_interface::{
    BackendInspectSnapshotRequest, BackendSnapshot, BackendSnapshotRecovery, Error, OperationId,
    ProviderRef, SandboxSnapshots, SnapshotState,
};
use serde_json::json;
use uuid::Uuid;

use super::support::{fixture::Fixture, requests, state::CAPTURE_SOURCE};

const CORRELATION: &str = "shared-capture";
const OPERATION: OperationId =
    OperationId::from_uuid(Uuid::from_u128(0x01234567_89ab_cdef_0123_456789abcdef));
const OTHER_SNAPSHOT: &str = "4a04b74989eeacad5aed90ce-11111111111111111111111111111111";
const OWN_SNAPSHOT: &str = "4a04b74989eeacad5aed90ce-0123456789abcdef0123456789abcdef";
const COLLISION: &str = "9550e70a7c3619220570a6ed-0123456789abcdef0123456789abcdef";
const OTHER_SOURCE: &str = "bx_33333333";

#[tokio::test]
async fn snapshot_recovery_waits_for_its_operation_name() {
    let fixture = Fixture::start().await;
    let mut request = requests::snapshot(CORRELATION);
    request.operation_id = OPERATION;
    {
        let mut state = fixture.state.lock().unwrap();
        for name in [
            CORRELATION,
            OTHER_SNAPSHOT,
            "4a04b74989eeacad5aed90ce-short",
        ] {
            state.snapshots.insert(
                name.to_owned(),
                json!({"name":name,"status":"ready","sourceSandboxId":CAPTURE_SOURCE,"createdAt":"2026-12-03T00:00:00Z"}),
            );
        }
    }

    assert_eq!(
        fixture
            .backend
            .recover_snapshot_create(request.clone())
            .await
            .unwrap(),
        BackendSnapshotRecovery::InProgress,
        "another operation's snapshot must not settle this capture"
    );

    fixture.state.lock().unwrap().snapshots.insert(
        OWN_SNAPSHOT.to_owned(),
        json!({"name":OWN_SNAPSHOT,"status":"ready","sourceSandboxId":CAPTURE_SOURCE,"createdAt":"2026-12-02T00:00:00Z"}),
    );

    assert_eq!(
        fixture
            .backend
            .recover_snapshot_create(request.clone())
            .await
            .unwrap(),
        BackendSnapshotRecovery::Recovered(BackendSnapshot {
            provider_ref: ProviderRef::new(OWN_SNAPSHOT),
            state: SnapshotState::Ready,
        })
    );
    assert_eq!(
        fixture
            .backend
            .snapshot_inventory(request.source_provider_ref, request.correlation_name)
            .await
            .unwrap()
            .snapshots,
        [
            ProviderRef::new(OTHER_SNAPSHOT),
            ProviderRef::new(OWN_SNAPSHOT)
        ]
    );
    assert!(fixture.captured().iter().all(|call| call.method == "GET"));
}

#[tokio::test]
async fn snapshot_inventory_separates_sources_with_a_shared_correlation() {
    let fixture = Fixture::start().await;
    {
        let mut state = fixture.state.lock().unwrap();
        for (source, name) in [
            (CAPTURE_SOURCE, OWN_SNAPSHOT),
            (OTHER_SOURCE, OTHER_SNAPSHOT),
        ] {
            state.snapshots.insert(
                name.to_owned(),
                json!({"name": name, "status": "ready", "sourceSandboxId": source}),
            );
        }
    }
    let from_capture_source = fixture
        .backend
        .snapshot_inventory(ProviderRef::new(CAPTURE_SOURCE), CORRELATION.to_owned())
        .await;
    let from_other_source = fixture
        .backend
        .snapshot_inventory(ProviderRef::new(OTHER_SOURCE), CORRELATION.to_owned())
        .await;
    assert!(
        matches!(from_capture_source, Ok(ref inventory) if inventory.snapshots == [ProviderRef::new(OWN_SNAPSHOT)])
            && matches!(from_other_source, Ok(ref inventory) if inventory.snapshots == [ProviderRef::new(OTHER_SNAPSHOT)]),
        "capture source: {from_capture_source:?}, other source: {from_other_source:?}"
    );
}

#[tokio::test]
async fn existing_name_wrong_source_and_failed_save_preserve_identity_without_post() {
    let fixture = Fixture::start().await;
    fixture.state.lock().unwrap().snapshots.insert(
        COLLISION.to_owned(),
        json!({"name":COLLISION,"status":"ready","sourceSandboxId":OTHER_SOURCE}),
    );
    let mut request = requests::snapshot("collision");
    request.operation_id = OPERATION;
    assert!(matches!(
        fixture.backend.create_snapshot(request.clone()).await,
        Err(Error::SnapshotReconciliationRequired { .. })
    ));
    assert_eq!(
        fixture
            .backend
            .recover_snapshot_create(request.clone())
            .await
            .unwrap(),
        BackendSnapshotRecovery::ReconciliationRequired
    );
    let wrong_source_inventory = fixture
        .backend
        .snapshot_inventory(
            request.source_provider_ref.clone(),
            request.correlation_name.clone(),
        )
        .await;
    fixture
        .state
        .lock()
        .unwrap()
        .snapshots
        .get_mut(COLLISION)
        .unwrap()["sourceSandboxId"] = CAPTURE_SOURCE.into();
    fixture
        .state
        .lock()
        .unwrap()
        .snapshots
        .get_mut(COLLISION)
        .unwrap()["status"] = "failed".into();
    assert_eq!(
        fixture
            .backend
            .recover_snapshot_create(request.clone())
            .await
            .unwrap(),
        BackendSnapshotRecovery::Recovered(BackendSnapshot {
            provider_ref: ProviderRef::new(COLLISION),
            state: SnapshotState::Failed,
        })
    );
    let inspected = fixture
        .backend
        .inspect_snapshot(BackendInspectSnapshotRequest {
            provider_ref: ProviderRef::new(COLLISION),
            source_provider_ref: request.source_provider_ref.clone(),
            correlation_name: "collision".to_owned(),
        })
        .await
        .unwrap();
    assert_eq!(inspected.state, SnapshotState::Failed);
    let mut before = request;
    before.before.snapshots = vec![ProviderRef::new(COLLISION)];
    let calls_before_create = fixture.captured().len();
    assert!(matches!(
        fixture.backend.create_snapshot(before.clone()).await,
        Err(Error::SnapshotReconciliationRequired { .. })
    ));
    assert_eq!(fixture.captured().len(), calls_before_create);
    let recovered = fixture.backend.recover_snapshot_create(before).await;
    let recovery_reads = fixture.captured().len() - calls_before_create;
    assert!(
        matches!(wrong_source_inventory, Ok(ref inventory) if inventory.snapshots.is_empty())
            && matches!(
                recovered,
                Ok(BackendSnapshotRecovery::ReconciliationRequired)
            )
            && recovery_reads == 0,
        "wrong-source inventory: {wrong_source_inventory:?}, recovery with nonempty before: {recovered:?}, {recovery_reads} recovery requests"
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|call| call.method == "POST")
            .count(),
        0
    );
    assert_eq!(
        fixture.state.lock().unwrap().snapshots[COLLISION]["status"],
        "failed"
    );
}
