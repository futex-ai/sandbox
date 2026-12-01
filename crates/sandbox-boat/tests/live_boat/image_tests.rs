//! Live image preparation, controller token removal, and snapshot restore.

use std::{io, time::Duration};

use sandbox_boat::runtime::api::BoatRuntimeApi;
use sandbox_interface::{
    BackendPrepareImageRequest, BackendReadFileRequest, ProviderRef, RealizeImageFileInput,
    ResourceOwner, SandboxFiles, SandboxImagePreparation,
};
use uuid::Uuid;

use super::support::{LiveCase, LiveResult, LiveStage, run_live};

const INPUT: &str = "boat-live-input.txt";
const PREPARED: &str = "boat-live-prepared.txt";
const ROOT: &str = "/workspace";
const CONTENT: &[u8] = b"boat-live-image";

#[tokio::test]
#[ignore = "requires BOAT_API_KEY and incurs live provider usage"]
async fn live_boat_prepared_image_restores_file_and_scrubs_controller_token() {
    run_live("Boat image preparation and restore", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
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
                root: ROOT.to_owned(),
                path: INPUT.to_owned(),
                bytes: CONTENT.to_vec(),
            }],
            setup_script: format!("cp {ROOT}/{INPUT} {ROOT}/{PREPARED}"),
            verify_commands: vec![format!("cmp -s {ROOT}/{INPUT} {ROOT}/{PREPARED}")],
        })
        .await
        .stage("prepare image")?;
    if prepared.source_provider_ref != source || prepared.size_bytes == 0 {
        return Err(io::Error::other(
            "Boat preparation changed the source identity or measured zero bytes",
        ));
    }
    eprintln!("Boat image measured {} bytes", prepared.size_bytes);
    check_controller_startup(case, &source).await?;

    let snapshot = case.capture_snapshot(source.clone()).await?;
    let restored = case
        .create_ready(case.sandbox_request(owner, Some(snapshot)))
        .await?;
    if restored.provider_ref == source {
        return Err(io::Error::other(
            "Boat image restore reused the source sandbox",
        ));
    }
    let file = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: restored.provider_ref,
            root: ROOT.to_owned(),
            path: PREPARED.to_owned(),
            offset: 0,
            max_bytes: 128,
        })
        .await
        .stage("read prepared file after restore")?;
    if file.bytes != CONTENT || file.total_size != CONTENT.len() as u64 {
        return Err(io::Error::other(
            "Boat restored file does not match the prepared bytes",
        ));
    }
    Ok(())
}

async fn check_controller_startup(case: &LiveCase, source: &ProviderRef) -> LiveResult<()> {
    let result = case
        .runtime
        .helper(
            source.as_str(),
            "/usr/bin/grep -Fq -- ASCII_TOKEN /home/user/.bashrc".to_owned(),
            Duration::from_secs(30),
        )
        .await
        .stage("inspect controller startup file for ASCII_TOKEN")?;
    match (result.normal, result.exit_code) {
        (true, Some(1)) => {
            eprintln!("Boat controller .bashrc contains no ASCII_TOKEN text after preparation");
            Ok(())
        }
        (true, Some(0)) => Err(io::Error::other(
            "ASCII_TOKEN remains in the Boat controller's .bashrc",
        )),
        _ => Err(io::Error::other(
            "Boat controller startup file could not be checked",
        )),
    }
}
