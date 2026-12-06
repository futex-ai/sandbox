//! Saved captures preserve exact source identity and disposable restore settings.

use sandbox_boat::{
    BoatAdapterError,
    control::{api::BoatControlApi, types::BoatSaveSnapshot},
};
use sandbox_interface::{
    BackendInspectSnapshotRequest, BackendSnapshot, BackendSnapshotCreateOutcome,
    BackendSnapshotRecovery, Error, OperationId, ProviderRef, SandboxLifecycle, SandboxSnapshots,
    SnapshotState,
};
use serde_json::json;
use uuid::Uuid;

use super::support::{
    fixture::Fixture,
    requests,
    state::{self, CAPTURE_SOURCE},
};

const OPERATION: OperationId =
    OperationId::from_uuid(Uuid::from_u128(0x01234567_89ab_cdef_0123_456789abcdef));
const OWNED_SNAPSHOT: &str = "7a7e1453317902420dfdc4e2-0123456789abcdef0123456789abcdef";
const AMBIGUOUS_SNAPSHOT: &str = "7e2cec589a5e65d829bbbc35-0123456789abcdef0123456789abcdef";

#[tokio::test]
async fn saving_is_pending_ready_is_recovered_and_restore_keeps_disposable_settings() {
    let fixture = Fixture::start().await;
    fixture.state.lock().unwrap().snapshot_status = "saving".to_owned();
    let mut request = requests::snapshot("owned-capture");
    request.operation_id = OPERATION;
    assert_eq!(
        fixture
            .backend
            .snapshot_inventory(
                request.source_provider_ref.clone(),
                request.correlation_name.clone()
            )
            .await
            .unwrap()
            .snapshots,
        []
    );
    assert_eq!(
        fixture
            .backend
            .create_snapshot(request.clone())
            .await
            .unwrap(),
        BackendSnapshotCreateOutcome::InProgress
    );
    assert_eq!(
        fixture
            .backend
            .recover_snapshot_create(request.clone())
            .await
            .unwrap(),
        BackendSnapshotRecovery::InProgress
    );
    fixture
        .state
        .lock()
        .unwrap()
        .snapshots
        .get_mut(OWNED_SNAPSHOT)
        .unwrap()["status"] = "ready".into();
    let recovered = fixture
        .backend
        .recover_snapshot_create(request.clone())
        .await
        .unwrap();
    let BackendSnapshotRecovery::Recovered(snapshot) = recovered else {
        panic!("expected recovered snapshot, got {recovered:?}");
    };
    assert_eq!(snapshot.state, SnapshotState::Ready);
    assert_eq!(snapshot.provider_ref.as_str(), OWNED_SNAPSHOT);
    assert_eq!(
        fixture
            .backend
            .inspect_snapshot(BackendInspectSnapshotRequest {
                provider_ref: snapshot.provider_ref.clone(),
                source_provider_ref: request.source_provider_ref,
                correlation_name: request.correlation_name,
            })
            .await
            .unwrap(),
        snapshot
    );
    let mut restore = requests::create();
    restore.snapshot_provider_ref = Some(snapshot.provider_ref.clone());
    let restored = fixture
        .backend
        .create_sandbox(restore.clone())
        .await
        .unwrap();
    assert_eq!(
        fixture
            .backend
            .recover_sandbox_create(restore)
            .await
            .unwrap()
            .unwrap(),
        restored
    );
    let calls = fixture.captured();
    let payload = &calls
        .iter()
        .find(|call| call.method == "POST" && call.path == "/api/v1/sandboxes")
        .unwrap()
        .body;
    assert_eq!(payload["from"], OWNED_SNAPSHOT);
    assert_eq!(
        payload["labels"]["sandbox.from"],
        format!("saved:{OWNED_SNAPSHOT}")
    );
    assert_eq!(payload["noEnv"], true);
    assert_eq!(payload["snapshots"], false);
    assert_eq!(payload["monitoring"], false);
    fixture
        .backend
        .delete_snapshot(snapshot.provider_ref.clone())
        .await
        .unwrap();
    fixture
        .backend
        .delete_snapshot(snapshot.provider_ref)
        .await
        .unwrap();
    let deletes = fixture
        .captured()
        .into_iter()
        .filter(|call| call.method == "DELETE")
        .collect::<Vec<_>>();
    assert_eq!(deletes.len(), 2);
    assert!(
        deletes
            .iter()
            .all(|call| !call.headers.contains_key("x-ascii-confirm-delete"))
    );
    assert!(
        fixture
            .state
            .lock()
            .unwrap()
            .sandboxes
            .contains_key(CAPTURE_SOURCE)
    );
}

#[tokio::test]
async fn inspection_accepts_a_legacy_name_for_the_recorded_source() {
    let fixture = Fixture::start().await;
    let name = "legacy-capture";
    fixture.state.lock().unwrap().snapshots.insert(
        name.to_owned(),
        json!({"name": name, "status": "ready", "sourceSandboxId": CAPTURE_SOURCE}),
    );
    let mut request = BackendInspectSnapshotRequest {
        provider_ref: ProviderRef::new(name),
        source_provider_ref: ProviderRef::new(CAPTURE_SOURCE),
        correlation_name: name.to_owned(),
    };
    let result = fixture.backend.inspect_snapshot(request.clone()).await;
    assert!(
        matches!(result, Ok(ref snapshot) if snapshot.provider_ref.as_str() == name
        && snapshot.state == SnapshotState::Ready),
        "{result:?}"
    );

    request.source_provider_ref = ProviderRef::new("bx_33333333");
    let result = fixture.backend.inspect_snapshot(request).await;
    assert!(
        matches!(
            result,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn ambiguous_saved_capture_recovers_by_exact_name_without_another_post() {
    let fixture = Fixture::start().await;
    fixture.state.lock().unwrap().save_reply = Some(state::error(503, "upstream_error"));
    let mut request = requests::snapshot("ambiguous-capture");
    request.operation_id = OPERATION;
    assert_eq!(
        fixture
            .backend
            .create_snapshot(request.clone())
            .await
            .unwrap(),
        BackendSnapshotCreateOutcome::DeliveryAmbiguous
    );
    assert_eq!(
        fixture
            .backend
            .recover_snapshot_create(request)
            .await
            .unwrap(),
        BackendSnapshotRecovery::Recovered(BackendSnapshot {
            provider_ref: ProviderRef::new(AMBIGUOUS_SNAPSHOT),
            state: SnapshotState::Ready
        })
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|call| call.method == "POST")
            .count(),
        1
    );
}

#[tokio::test]
async fn disposable_sources_cannot_be_captured_by_adapter_or_provider_fixture() {
    let fixture = Fixture::start().await;
    let source = fixture
        .backend
        .create_sandbox(requests::create())
        .await
        .unwrap();
    let mut capture = requests::snapshot("forbidden-capture");
    capture.source_provider_ref = source.provider_ref.clone();
    assert!(matches!(
        fixture.backend.create_snapshot(capture).await,
        Err(Error::Internal(_))
    ));
    let control = fixture.control(Default::default());
    assert!(matches!(
        control
            .save_snapshot(BoatSaveSnapshot {
                sandbox_id: source.provider_ref.as_str().to_owned(),
                name: "provider-forbidden".to_owned(),
            })
            .await,
        Err(BoatAdapterError::InvalidRequest)
    ));
    assert_eq!(fixture.state.lock().unwrap().snapshots.len(), 0);
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|call| call.method == "POST" && call.path == "/api/v1/saved-snapshots")
            .count(),
        1
    );
}
