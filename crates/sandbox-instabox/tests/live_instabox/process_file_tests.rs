//! Shared process and file probes plus chunked transfers and read-only exec.

use std::time::Duration;

use sandbox_interface::{
    BackendReadFileRequest, BackendReadOnlyExecRequest, BackendWriteFileRequest, SandboxFiles,
    SandboxLifetime, SandboxProcesses,
    conformance::{exercise_files, exercise_processes},
};

use super::support::{LiveCase, LiveResult, LiveStage, WORKSPACE, agent_owner, run_live};

const FILE: &str = "instabox-live-chunked.bin";
const FILE_BYTES: usize = 5 * 1024 * 1024 + 17;
const RANGE_OFFSET: usize = 786_437;
const RANGE_BYTES: usize = 1024;

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_processes_and_files_keep_exact_bytes() {
    run_live("InstaBox processes and files", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(agent_owner(), SandboxLifetime::IdleAutoPause, None, None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    exercise_processes(&case.backend, sandbox.clone())
        .await
        .stage("shared process probe")?;
    exercise_files(&case.backend, sandbox.clone())
        .await
        .stage("shared file probe")?;

    let bytes: Vec<_> = (0..FILE_BYTES).map(|index| (index % 251) as u8).collect();
    case.backend
        .write_file(BackendWriteFileRequest {
            sandbox_provider_ref: sandbox.clone(),
            root: WORKSPACE.to_owned(),
            path: FILE.to_owned(),
            bytes: bytes.clone(),
        })
        .await
        .stage("write staged file")?;
    let read = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: sandbox.clone(),
            root: WORKSPACE.to_owned(),
            path: FILE.to_owned(),
            offset: 0,
            max_bytes: FILE_BYTES,
        })
        .await
        .stage("read whole chunked file")?;
    assert_eq!(read.total_size, FILE_BYTES as u64);
    assert!(
        read.bytes == bytes,
        "whole file read changed the staged bytes"
    );
    let range = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: sandbox.clone(),
            root: WORKSPACE.to_owned(),
            path: FILE.to_owned(),
            offset: RANGE_OFFSET as u64,
            max_bytes: RANGE_BYTES,
        })
        .await
        .stage("read file range")?;
    assert_eq!(range.total_size, FILE_BYTES as u64);
    assert!(
        range.bytes == bytes[RANGE_OFFSET..RANGE_OFFSET + RANGE_BYTES],
        "file range read returned different bytes"
    );

    let output = case
        .backend
        .read_only_exec(BackendReadOnlyExecRequest {
            sandbox_provider_ref: sandbox,
            cwd: WORKSPACE.to_owned(),
            executable: "/bin/sh".to_owned(),
            args: vec![
                "-c".to_owned(),
                "printf %s instabox-live-read-only".to_owned(),
            ],
            output_limit: 4096,
            timeout: Duration::from_secs(30),
        })
        .await
        .stage("run read-only exec")?;
    assert_eq!(output.exit_code, 0);
    assert!(
        output.bytes == b"instabox-live-read-only",
        "read-only exec returned different bytes"
    );
    Ok(())
}
