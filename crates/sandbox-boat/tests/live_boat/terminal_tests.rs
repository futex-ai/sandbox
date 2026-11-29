//! Live terminal input, retained output, and creation after sandbox resume.

use std::{io, time::Duration};

use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    OperationId, ProviderRef, ResourceOwner, SandboxLifetime, SandboxResumableLifecycle,
    SandboxState, SandboxTerminals, TerminalId, TerminalState, exercise_terminals,
};
use tokio::time::timeout;
use uuid::Uuid;

use super::support::{LiveCase, LiveResult, LiveStage, PROFILE, run_live};

const LOG_LIMIT: usize = 2 * 1024 * 1024;
const CASE_BUDGET: Duration = Duration::from_secs(8 * 60);
const OUTPUT_BUDGET: Duration = Duration::from_secs(30);
const READ_WAIT: Duration = Duration::from_secs(10);
const BEFORE_INPUT: &[u8] = b"printf '%s%s\\n' 'sandbox-terminal-' 'before-resume-ready'\n";
const BEFORE_MARKER: &[u8] = b"sandbox-terminal-before-resume-ready";
const AFTER_INPUT: &[u8] = b"printf '%s%s\\n' 'sandbox-terminal-' 'after-resume-ready'\n";
const AFTER_MARKER: &[u8] = b"sandbox-terminal-after-resume-ready";

#[tokio::test]
#[ignore = "requires BOAT_API_KEY and incurs live provider usage"]
async fn live_boat_terminals_keep_transcript_and_work_after_resume() {
    run_live(
        "Boat terminal pause and resume",
        async |case: &mut LiveCase| {
            timeout(CASE_BUDGET, pause_resume(case))
                .await
                .stage("terminal pause and resume scenario deadline")?
        },
    )
    .await;
    run_live("Boat terminal conformance", async |case: &mut LiveCase| {
        timeout(
            CASE_BUDGET,
            exercise_terminals(case, &case.backend, PROFILE, SandboxLifetime::IdleAutoPause),
        )
        .await
        .stage("shared terminal conformance probe deadline")?
        .stage("shared terminal conformance probe")
    })
    .await;
}

async fn pause_resume(case: &LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4()), None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    let backend = &case.backend;
    let initial = terminal_with_output(backend, &sandbox, BEFORE_INPUT, BEFORE_MARKER)
        .await
        .stage("exercise terminal before pause")?;
    let inspected = backend
        .inspect_terminal(sandbox.clone(), initial.provider_ref.clone())
        .await
        .stage("inspect initial terminal")?;
    assert_eq!(inspected.state, TerminalState::Ready);
    assert!(
        inspected.provider_ref == initial.provider_ref
            && inspected.provider_log_path == initial.provider_log_path,
        "terminal inspection changed the identity or transcript path"
    );
    eprintln!("Boat terminal input, output, and Ready inspection passed");

    backend
        .close_terminal(sandbox.clone(), initial.provider_ref.clone())
        .await
        .stage("close initial terminal")?;
    backend
        .close_terminal(sandbox.clone(), initial.provider_ref.clone())
        .await
        .stage("close initial terminal again")?;
    let state = wait_for_marker(backend, &sandbox, &initial, BEFORE_MARKER)
        .await
        .stage("read the transcript after closing twice")?;
    assert_eq!(state, TerminalState::Exited);
    eprintln!("Boat terminal closed twice and retained its transcript");

    let paused = backend
        .pause_sandbox(sandbox.clone())
        .await
        .stage("pause sandbox")?;
    assert_eq!(paused.state, SandboxState::Paused);
    assert!(
        paused.provider_ref == sandbox,
        "pause changed the sandbox identity"
    );
    let resumed = backend
        .resume_sandbox(sandbox.clone())
        .await
        .stage("resume sandbox")?;
    assert_eq!(resumed.state, SandboxState::Ready);
    assert!(
        resumed.provider_ref == sandbox,
        "resume changed the sandbox identity"
    );
    let after_resume = terminal_with_output(backend, &sandbox, AFTER_INPUT, AFTER_MARKER)
        .await
        .stage("exercise terminal after resume")?;
    assert!(
        after_resume.provider_ref != initial.provider_ref,
        "resume reused the closed terminal"
    );
    backend
        .close_terminal(sandbox, after_resume.provider_ref)
        .await
        .stage("close terminal after resume")?;
    eprintln!("Boat sandbox paused and resumed and a new terminal returned output");
    Ok(())
}

async fn terminal_with_output(
    backend: &dyn SandboxTerminals,
    sandbox: &ProviderRef,
    input: &[u8],
    marker: &[u8],
) -> LiveResult<BackendTerminal> {
    let terminal = backend
        .create_terminal(BackendTerminalCreateRequest {
            terminal_id: TerminalId::new(),
            operation_id: OperationId::new(),
            sandbox_provider_ref: sandbox.clone(),
            cwd: None,
            provider_log_limit: LOG_LIMIT,
        })
        .await
        .stage("create terminal")?;
    assert_eq!(terminal.state, TerminalState::Ready);
    backend
        .write_terminal(BackendInputRequest {
            sandbox_provider_ref: sandbox.clone(),
            terminal_provider_ref: terminal.provider_ref.clone(),
            input: input.to_vec(),
        })
        .await
        .stage("write terminal input")?;
    let state = wait_for_marker(backend, sandbox, &terminal, marker).await?;
    assert_eq!(state, TerminalState::Ready);
    Ok(terminal)
}

async fn wait_for_marker(
    backend: &dyn SandboxTerminals,
    sandbox: &ProviderRef,
    terminal: &BackendTerminal,
    marker: &[u8],
) -> LiveResult<TerminalState> {
    timeout(OUTPUT_BUDGET, async {
        let mut transcript = Vec::new();
        loop {
            let offset = transcript.len() as u64;
            let output = backend
                .read_terminal(BackendOutputRequest {
                    sandbox_provider_ref: sandbox.clone(),
                    terminal_provider_ref: terminal.provider_ref.clone(),
                    provider_log_path: terminal.provider_log_path.clone(),
                    offset,
                    max_bytes: 4096,
                    provider_log_limit: LOG_LIMIT,
                    wait: READ_WAIT,
                })
                .await
                .stage("read terminal output")?;
            assert_eq!(output.next_offset, offset + output.bytes.len() as u64);
            assert!(output.next_offset <= output.total_size && !output.overflowed);
            transcript.extend(output.bytes);
            if transcript
                .windows(marker.len())
                .any(|bytes| bytes == marker)
            {
                return Ok(output.state);
            }
            if output.state == TerminalState::Exited && output.next_offset == output.total_size {
                return Err(io::Error::other(
                    "terminal exited before the shell output marker",
                ));
            }
        }
    })
    .await
    .stage("wait for terminal output marker")?
}
