//! Preparation and restore of a platform-owned machine with a private port.

use sandbox_interface::{
    BackendPortIngressRequest, BackendPrepareImageRequest, BackendReadFileRequest,
    RealizeImageFileInput, ResourceOwner, SandboxFiles, SandboxImagePreparation, SandboxLifetime,
    SandboxPortIngress,
};
use uuid::Uuid;

use super::support::{LiveCase, LiveResult, LiveStage, WORKSPACE, run_live};

const INPUT: &str = "instabox-live-input.txt";
const PREPARED: &str = "instabox-live-prepared.txt";
const CONTENT: &[u8] = b"instabox-live-image";

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_prepared_image_restores_file() {
    run_live("InstaBox image preparation and restore", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let owner = ResourceOwner::platform(Uuid::new_v4());
    let request = case.sandbox_request(owner, SandboxLifetime::IdleAutoPause, None, None);
    let sandbox_id = request.sandbox_id;
    let source = case.create_ready(request).await?.provider_ref;
    case.backend
        .port_ingress(BackendPortIngressRequest {
            sandbox_provider_ref: source.clone(),
            port: 49152,
        })
        .await
        .stage("publish private port before image preparation")?;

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
            setup_script: format!("cp {WORKSPACE}/{INPUT} {WORKSPACE}/{PREPARED}"),
            verify_commands: vec![format!("cmp -s {WORKSPACE}/{INPUT} {WORKSPACE}/{PREPARED}")],
        })
        .await
        .stage("prepare image")?;
    assert!(
        prepared.source_provider_ref == source,
        "image preparation changed the source identity"
    );
    assert!(
        prepared.size_bytes > 0,
        "image preparation measured zero bytes"
    );
    eprintln!("InstaBox image measured {} bytes", prepared.size_bytes);

    let snapshot = case.capture_snapshot(source.clone()).await?;
    let restored = case.restore_snapshot(owner, &source, snapshot).await?;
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
        .stage("read prepared file after restore")?;
    assert_eq!(file.total_size, CONTENT.len() as u64);
    assert!(
        file.bytes == CONTENT,
        "image restore did not preserve the prepared file bytes"
    );
    Ok(())
}
