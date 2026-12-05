//! Live saved snapshot conformance, image preparation, and restore.

use std::{io, time::Duration};

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendPrepareImageRequest,
    BackendReadFileRequest, BackendSnapshot, BackendSnapshotCreateOutcome, BackendSnapshotRecovery,
    OperationId, ProviderRef, RealizeImageFileInput, ResourceOwner, SandboxFiles,
    SandboxImagePreparation, SandboxLifecycle, SandboxSnapshots, SandboxState, SnapshotId,
    SnapshotState, conformance::exercise_snapshots,
};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::{
    support::{LiveCase, LiveProfile, LiveResult, LiveStage, WORKSPACE, run_live},
    templates::SnapshotCleanup,
};

const CAPTURE_BUDGET: Duration = Duration::from_secs(180);
const INPUT: &str = "live-image-input.txt";
const PREPARED: &str = "live-image-prepared.txt";
const CONTENT: &[u8] = b"sandbox-live-image";

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_saved_snapshot_is_recoverable_and_deletable() {
    run_live(LiveProfile::General, async |case: &mut LiveCase| {
        let owner = ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4());
        let source = case.create_ready(case.sandbox_request(owner, None)).await?;
        case.track_snapshot_attempt().await?;
        exercise_snapshots(&case.backend, source.provider_ref)
            .await
            .stage("saved snapshot create, recovery, inspection, and deletion")?;
        case.snapshot = SnapshotCleanup::Deleted;
        Ok(())
    })
    .await;
}

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_prepared_image_restores_from_revision_one() {
    run_live(LiveProfile::General, check_image_restore).await;
}

async fn check_image_restore(case: &mut LiveCase) -> LiveResult<()> {
    let owner = ResourceOwner::platform(Uuid::new_v4());
    let request = case.sandbox_request(owner, None);
    let sandbox_id = request.sandbox_id;
    let source = case.create_ready(request).await?.provider_ref;
    let prepared = case
        .backend
        .prepare_image(BackendPrepareImageRequest {
            sandbox_id,
            source_provider_ref: source.clone(),
            owner,
            input_files: vec![RealizeImageFileInput {
                root: WORKSPACE.to_owned(),
                path: INPUT.to_owned(),
                bytes: CONTENT.to_vec(),
            }],
            setup_script: image_script("prepared.write_bytes(source.read_bytes())"),
            verify_commands: vec![image_script(
                "assert prepared.read_bytes() == source.read_bytes()",
            )],
        })
        .await
        .stage("prepare and measure image source")?;
    assert_eq!(prepared.source_provider_ref, source);
    assert!(
        prepared.size_bytes > 0,
        "image preparation measured zero bytes"
    );

    let snapshot = capture_snapshot(case, &source).await?;
    let inspected = case
        .backend
        .inspect_sandbox(source.clone())
        .await
        .stage("inspect capture source")?;
    assert_eq!(inspected.state, SandboxState::Ready);
    let restored = case
        .create_ready(case.sandbox_request(owner, Some(snapshot)))
        .await?
        .provider_ref;
    assert_ne!(
        restored, source,
        "snapshot restore reused the source instance"
    );
    let file = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: restored,
            root: WORKSPACE.to_owned(),
            path: PREPARED.to_owned(),
            offset: 0,
            max_bytes: 128,
        })
        .await
        .stage("read workspace file from restored image")?;
    assert!(
        file.bytes == CONTENT,
        "restored image changed the prepared bytes"
    );
    assert_eq!(file.total_size, CONTENT.len() as u64);
    Ok(())
}

fn image_script(operation: &str) -> String {
    format!(
        "/usr/bin/python3 -I -S -c 'from pathlib import Path; import sys; \
         source, prepared = map(Path, sys.argv[1:]); {operation}' \
         {WORKSPACE}/{INPUT} {WORKSPACE}/{PREPARED}"
    )
}

async fn capture_snapshot(case: &mut LiveCase, source: &ProviderRef) -> LiveResult<ProviderRef> {
    let correlation = case.deployment.clone();
    let before = case
        .backend
        .snapshot_inventory(source.clone(), correlation.clone())
        .await
        .stage("read snapshot inventory before capture")?;
    assert!(before.snapshots.is_empty(), "live snapshot already exists");
    let request = BackendCreateSnapshotRequest {
        snapshot_id: SnapshotId::new(),
        operation_id: OperationId::new(),
        source_provider_ref: source.clone(),
        correlation_name: correlation,
        before,
    };
    case.track_snapshot_attempt().await?;
    let acknowledged = match case
        .backend
        .create_snapshot(request.clone())
        .await
        .stage("capture image once")?
    {
        BackendSnapshotCreateOutcome::Created(snapshot) => {
            case.track_snapshot(&snapshot.provider_ref)?;
            Some(snapshot.provider_ref)
        }
        BackendSnapshotCreateOutcome::Refused(refusal) => {
            case.snapshot = SnapshotCleanup::Unused;
            return Err(sandbox_interface::Error::SnapshotCaptureRefused(refusal))
                .stage("capture image once");
        }
        BackendSnapshotCreateOutcome::InProgress
        | BackendSnapshotCreateOutcome::DeliveryAmbiguous => None,
    };
    let saved = wait_for_snapshot(&case.backend, &request).await?;
    assert!(
        acknowledged.is_none_or(|reference| saved.provider_ref == reference),
        "snapshot recovery changed identity"
    );
    let name = case.track_snapshot(&saved.provider_ref)?;
    assert_eq!(saved.state, SnapshotState::Ready);
    let template = case
        .control
        .template(&name)
        .await?
        .ok_or_else(|| io::Error::other("saved template is absent"))?;
    let description = format!(
        "operation={} source={} correlation={}",
        request.operation_id,
        source.as_str(),
        request.correlation_name
    );
    assert!(
        template["description"].as_str() == Some(description.as_str()),
        "saved template changed the capture description"
    );
    assert_eq!(template["revision"].as_u64(), Some(1));

    let inspected = case
        .backend
        .inspect_snapshot(BackendInspectSnapshotRequest {
            provider_ref: saved.provider_ref.clone(),
            source_provider_ref: source.clone(),
            correlation_name: request.correlation_name,
        })
        .await
        .stage("inspect pinned saved snapshot")?;
    assert_eq!(inspected, saved);
    Ok(saved.provider_ref)
}

async fn wait_for_snapshot(
    snapshots: &dyn SandboxSnapshots,
    request: &BackendCreateSnapshotRequest,
) -> LiveResult<BackendSnapshot> {
    timeout(CAPTURE_BUDGET, async {
        loop {
            match snapshots
                .recover_snapshot_create(request.clone())
                .await
                .stage("recover capture by exact operation, description, and revision")?
            {
                BackendSnapshotRecovery::Recovered(snapshot) => return Ok(snapshot),
                BackendSnapshotRecovery::InProgress => sleep(Duration::from_secs(2)).await,
                BackendSnapshotRecovery::ReconciliationRequired => {
                    return Err(io::Error::other(
                        "snapshot description or revision could not be confirmed",
                    ));
                }
            }
        }
    })
    .await
    .stage("wait for live snapshot readiness")?
}
