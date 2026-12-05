//! Saved snapshot inspection and exact file restore on a new machine.

use sandbox_interface::{
    BackendInspectSnapshotRequest, BackendReadFileRequest, BackendWriteFileRequest, SandboxFiles,
    SandboxLifetime, SandboxSnapshots, SnapshotState,
};

use super::support::{LiveCase, LiveResult, LiveStage, WORKSPACE, agent_owner, run_live};

const FILE: &str = "instabox-live-snapshot.txt";
const CONTENT: &[u8] = b"instabox-live-snapshot";

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_snapshot_restores_file_on_new_machine() {
    run_live("InstaBox snapshot and restore", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let owner = agent_owner();
    let request = case.sandbox_request(owner, SandboxLifetime::IdleAutoPause, None, None);
    let source = case.create_ready(request).await?.provider_ref;
    case.backend
        .write_file(BackendWriteFileRequest {
            sandbox_provider_ref: source.clone(),
            root: WORKSPACE.to_owned(),
            path: FILE.to_owned(),
            bytes: CONTENT.to_vec(),
        })
        .await
        .stage("write file before snapshot capture")?;

    let snapshot = case.capture_snapshot(source.clone()).await?;
    let inspected = case
        .backend
        .inspect_snapshot(BackendInspectSnapshotRequest {
            provider_ref: snapshot.clone(),
            source_provider_ref: source.clone(),
            correlation_name: case.deployment_id.clone(),
        })
        .await
        .stage("inspect saved snapshot")?;
    assert!(
        inspected.provider_ref == snapshot,
        "snapshot inspection changed the identity"
    );
    assert_eq!(inspected.state, SnapshotState::Ready);

    let restored = case.restore_snapshot(owner, &source, snapshot).await?;
    let file = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: restored,
            root: WORKSPACE.to_owned(),
            path: FILE.to_owned(),
            offset: 0,
            max_bytes: 128,
        })
        .await
        .stage("read file after snapshot restore")?;
    assert_eq!(file.total_size, CONTENT.len() as u64);
    assert!(
        file.bytes == CONTENT,
        "snapshot restore did not preserve the file bytes"
    );
    Ok(())
}
