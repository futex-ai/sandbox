//! Live disk persistence through the public pause and resume calls.

use std::io;

use sandbox_interface::{
    BackendReadFileRequest, BackendWriteFileRequest, ResourceOwner, SandboxFiles, SandboxLifecycle,
    SandboxResumableLifecycle, SandboxState,
};
use uuid::Uuid;

use super::support::{LiveCase, LiveResult, LiveStage, run_live};

const ROOT: &str = "/workspace";
const FILE: &str = "boat-live-resume.txt";
const CONTENT: &[u8] = b"boat-live-resume";

#[tokio::test]
#[ignore = "requires BOAT_API_KEY and incurs live provider usage"]
async fn live_boat_stop_resume_preserves_file_and_identity() {
    run_live("Boat stop and resume", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4()), None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    case.backend
        .write_file(BackendWriteFileRequest {
            sandbox_provider_ref: sandbox.clone(),
            root: ROOT.to_owned(),
            path: FILE.to_owned(),
            bytes: CONTENT.to_vec(),
        })
        .await
        .stage("write file before pause")?;

    let paused = case
        .backend
        .pause_sandbox(sandbox.clone())
        .await
        .stage("pause sandbox")?;
    let inspected = case
        .backend
        .inspect_sandbox(sandbox.clone())
        .await
        .stage("inspect paused sandbox")?;
    if [paused, inspected]
        .into_iter()
        .any(|reply| reply.provider_ref != sandbox || reply.state != SandboxState::Paused)
    {
        return Err(io::Error::other(
            "Boat pause did not leave the original sandbox Paused",
        ));
    }

    let resumed = case
        .backend
        .resume_sandbox(sandbox.clone())
        .await
        .stage("resume sandbox")?;
    let inspected = case
        .backend
        .inspect_sandbox(sandbox.clone())
        .await
        .stage("inspect resumed sandbox")?;
    if [resumed, inspected]
        .into_iter()
        .any(|reply| reply.provider_ref != sandbox || reply.state != SandboxState::Ready)
    {
        return Err(io::Error::other(
            "Boat resume did not return the original sandbox to Ready",
        ));
    }
    let file = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: sandbox,
            root: ROOT.to_owned(),
            path: FILE.to_owned(),
            offset: 0,
            max_bytes: 128,
        })
        .await
        .stage("read file after resume")?;
    if file.bytes != CONTENT || file.total_size != CONTENT.len() as u64 {
        return Err(io::Error::other(
            "Boat resume did not preserve the file bytes",
        ));
    }
    Ok(())
}
