//! Live terminal input, retained output, and shared terminal conformance.

use std::{io, time::Duration};

use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    OperationId, ProviderRef, ResourceOwner, SandboxLifetime, SandboxTerminals, TerminalId,
    TerminalState, exercise_terminals,
};
use tokio::time::timeout;
use uuid::Uuid;

use super::support::{LiveCase, LiveProfile, LiveResult, LiveStage, PROFILE, WORKSPACE, run_live};

const LOG_LIMIT: usize = 2 * 1024 * 1024;
const OUTPUT_BUDGET: Duration = Duration::from_secs(30);
const READ_WAIT: Duration = Duration::from_secs(10);
const INPUT: &[u8] = b"printf '%s%s\\n' 'sandbox-terminal-' 'live-ready'\n";
const MARKER: &[u8] = b"sandbox-terminal-live-ready";

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_terminal_returns_output_and_retains_it_after_close() {
    run_live(LiveProfile::General, check_terminal).await;
    run_live(LiveProfile::General, async |case: &mut LiveCase| {
        exercise_terminals(case, &case.backend, PROFILE, SandboxLifetime::IdleAutoPause)
            .await
            .stage("shared terminal conformance probe")
    })
    .await;
}

async fn check_terminal(case: &mut LiveCase) -> LiveResult<()> {
    let owner = ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4());
    let sandbox = case
        .create_ready(case.sandbox_request(owner, None))
        .await?
        .provider_ref;
    let backend = &case.backend;
    let terminal = backend
        .create_terminal(BackendTerminalCreateRequest {
            terminal_id: TerminalId::new(),
            operation_id: OperationId::new(),
            sandbox_provider_ref: sandbox.clone(),
            cwd: Some(WORKSPACE.to_owned()),
            provider_log_limit: LOG_LIMIT,
        })
        .await
        .stage("create terminal")?;
    assert_eq!(terminal.state, TerminalState::Ready);

    let output = async {
        backend
            .write_terminal(BackendInputRequest {
                sandbox_provider_ref: sandbox.clone(),
                terminal_provider_ref: terminal.provider_ref.clone(),
                input: INPUT.to_vec(),
            })
            .await
            .stage("write terminal input")?;
        wait_for_marker(backend, &sandbox, &terminal).await
    }
    .await;
    let close = backend
        .close_terminal(sandbox.clone(), terminal.provider_ref.clone())
        .await
        .stage("close terminal");
    assert_eq!(output?, TerminalState::Ready);
    close?;

    let state = wait_for_marker(backend, &sandbox, &terminal)
        .await
        .stage("read retained transcript after close")?;
    assert_eq!(state, TerminalState::Exited);
    Ok(())
}

async fn wait_for_marker(
    backend: &dyn SandboxTerminals,
    sandbox: &ProviderRef,
    terminal: &BackendTerminal,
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
            if output.next_offset != offset + output.bytes.len() as u64
                || output.next_offset > output.total_size
                || output.overflowed
            {
                return Err(io::Error::other(
                    "terminal returned an invalid output range",
                ));
            }
            transcript.extend(output.bytes);
            if transcript
                .windows(MARKER.len())
                .any(|bytes| bytes == MARKER)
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
