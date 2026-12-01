//! Shared snapshot probe and captured-snapshot restore over the fake API.

use sandbox_interface::{
    BackendSnapshotCreateOutcome, BackendSnapshotRecovery, Error, ProviderRef, ResourceKind,
    SandboxConsumer, SandboxLifecycle, SandboxSnapshots, SandboxState, SnapshotState,
    conformance::exercise_snapshots,
};

use super::support::{
    fixture::Fixture,
    requests::{CREATED_ID, create_request, snapshot_request},
    snapshots::CAPTURED_SNAPSHOT_ID,
    state::MACHINE_ID,
};

#[tokio::test]
async fn shared_snapshot_probe_cleans_up_capture_and_preserves_source() {
    let fixture = Fixture::start().await;
    let result = exercise_snapshots(&fixture.backend(), ProviderRef::new(MACHINE_ID)).await;
    assert!(matches!(result, Ok(())), "{result:?}");
    assert_eq!(fixture.snapshot_count(), 0);
    assert_eq!(fixture.machine_count(), 1);
    assert_eq!(fixture.machine(MACHINE_ID)["state"], "running");
}

#[tokio::test]
async fn shared_snapshot_probe_cleans_up_failed_capture_and_preserves_source() {
    let fixture = Fixture::start().await;
    fixture.set_snapshot_completion("failed");
    let result = exercise_snapshots(&fixture.backend(), ProviderRef::new(MACHINE_ID)).await;
    assert!(
        matches!(
            result,
            Err(Error::SnapshotStateConflict {
                state: SnapshotState::Failed
            })
        ),
        "{result:?}"
    );
    assert_eq!(fixture.snapshot_count(), 0);
    assert_eq!(fixture.machine_count(), 1);
    assert_eq!(fixture.machine(MACHINE_ID)["state"], "running");
}

#[tokio::test]
async fn captured_snapshot_restores_and_recovers_without_a_preflight_read() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let captured = backend.create_snapshot(snapshot_request()).await;
    assert!(
        matches!(captured, Ok(BackendSnapshotCreateOutcome::InProgress)),
        "{captured:?}"
    );
    let saved = backend.recover_snapshot_create(snapshot_request()).await;
    assert!(
        matches!(saved, Ok(BackendSnapshotRecovery::Recovered(ref value))
        if value.provider_ref.as_str() == CAPTURED_SNAPSHOT_ID && value.state == SnapshotState::Ready),
        "{saved:?}"
    );
    let snapshot_id = ProviderRef::new(CAPTURED_SNAPSHOT_ID);
    let mut request = create_request();
    request.snapshot_provider_ref = Some(snapshot_id.clone());
    let before = fixture.captured().len();
    let created = backend.create_sandbox(request.clone()).await;
    assert!(
        matches!(created, Ok(ref sandbox) if sandbox.provider_ref.as_str() == CREATED_ID && sandbox.state == SandboxState::Creating),
        "{created:?}"
    );
    let calls = fixture.captured();
    assert_eq!(calls.len(), before + 1);
    let restore = &calls[before];
    assert_eq!(
        (restore.method.as_str(), restore.path.as_str()),
        ("POST", "/v1/machines")
    );
    assert_eq!(restore.body["snapshotId"], "sn_aaaaaaaaaaaaaaaaaaaaaaaaab");
    assert!(restore.body.get("templateId").is_none());
    assert_eq!(
        fixture.machine(CREATED_ID)["snapshot"]["id"],
        "sn_aaaaaaaaaaaaaaaaaaaaaaaaab"
    );
    let recovered = backend.recover_sandbox_create(request.clone()).await;
    assert!(
        matches!(recovered, Ok(Some(ref sandbox)) if sandbox.provider_ref.as_str() == CREATED_ID && sandbox.state == SandboxState::Ready),
        "{recovered:?}"
    );

    request.consumer = SandboxConsumer::Browser;
    let before = fixture.captured().len();
    let browser = backend.create_sandbox(request).await;
    assert!(
        matches!(browser, Err(Error::SandboxCreateNotSent { ref source })
        if matches!(source.as_ref(), Error::RuntimeConsumerRequired {
            resource: ResourceKind::Snapshot, consumer: SandboxConsumer::Browser,
        })),
        "{browser:?}"
    );
    assert_eq!(fixture.captured().len(), before);
    let deleted = backend.delete_snapshot(snapshot_id).await;
    assert!(matches!(deleted, Ok(())), "{deleted:?}");
    assert_eq!(fixture.machine_count(), 2);
}
