//! Suspend and resume conformance and exact file persistence.

use sandbox_interface::{
    BackendReadFileRequest, BackendWriteFileRequest, SandboxFiles, SandboxLifecycle,
    SandboxLifetime, SandboxResumableLifecycle, SandboxState,
    conformance::exercise_resumable_lifecycle,
};

use super::support::{LiveCase, LiveResult, LiveStage, PROFILE, WORKSPACE, agent_owner, run_live};

const FILE: &str = "instabox-live-resume.txt";
const CONTENT: &[u8] = b"instabox-live-resume";

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_resumable_probe_pauses_and_resumes() {
    run_live("InstaBox resumable conformance", async |case| {
        exercise_resumable_lifecycle(case, &case.backend, PROFILE)
            .await
            .stage("shared resumable probe")
    })
    .await;
}

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_suspend_resume_preserves_file_and_identity() {
    run_live("InstaBox suspend and resume", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(agent_owner(), SandboxLifetime::IdleAutoPause, None, None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    case.backend
        .write_file(BackendWriteFileRequest {
            sandbox_provider_ref: sandbox.clone(),
            root: WORKSPACE.to_owned(),
            path: FILE.to_owned(),
            bytes: CONTENT.to_vec(),
        })
        .await
        .stage("write file before suspend")?;

    let paused = case
        .backend
        .pause_sandbox(sandbox.clone())
        .await
        .stage("suspend sandbox")?;
    let inspected = case
        .inspect_sandbox(sandbox.clone())
        .await
        .stage("inspect suspended sandbox")?;
    for reply in [paused, inspected] {
        assert!(
            reply.provider_ref == sandbox,
            "suspend changed the machine identity"
        );
        assert_eq!(reply.state, SandboxState::Paused);
    }

    let resumed = case
        .backend
        .resume_sandbox(sandbox.clone())
        .await
        .stage("resume sandbox")?;
    let inspected = case
        .inspect_sandbox(sandbox.clone())
        .await
        .stage("inspect resumed sandbox")?;
    for reply in [resumed, inspected] {
        assert!(
            reply.provider_ref == sandbox,
            "resume changed the machine identity"
        );
        assert_eq!(reply.state, SandboxState::Ready);
    }
    let file = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: sandbox,
            root: WORKSPACE.to_owned(),
            path: FILE.to_owned(),
            offset: 0,
            max_bytes: 128,
        })
        .await
        .stage("read file after resume")?;
    assert_eq!(file.total_size, CONTENT.len() as u64);
    assert!(
        file.bytes == CONTENT,
        "resume did not preserve the file bytes"
    );
    Ok(())
}
