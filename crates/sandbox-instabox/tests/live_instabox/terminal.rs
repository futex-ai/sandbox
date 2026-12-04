//! Shared terminal requests and transcript checks for the live scenarios.

use std::{io, time::Duration};

use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    BackendTerminalOutput, OperationId, ProviderRef, SandboxTerminals, TerminalId, TerminalState,
};
use tokio::time::timeout;

use super::support::{LiveResult, LiveStage};

/// Provider-side transcript cap shared by create and read requests.
pub(super) const LOG_LIMIT: usize = 2 * 1024 * 1024;
const OUTPUT_BUDGET: Duration = Duration::from_secs(30);
const READ_WAIT: Duration = Duration::from_secs(10);

/// Builds a request for one uniquely identified terminal.
pub(super) fn terminal_request(sandbox: &ProviderRef) -> BackendTerminalCreateRequest {
    BackendTerminalCreateRequest {
        terminal_id: TerminalId::new(),
        operation_id: OperationId::new(),
        sandbox_provider_ref: sandbox.clone(),
        cwd: None,
        provider_log_limit: LOG_LIMIT,
    }
}

/// Addresses input to the exact terminal in the original sandbox.
pub(super) fn input_request(
    sandbox: &ProviderRef,
    terminal: &BackendTerminal,
    input: &[u8],
) -> BackendInputRequest {
    BackendInputRequest {
        sandbox_provider_ref: sandbox.clone(),
        terminal_provider_ref: terminal.provider_ref.clone(),
        input: input.to_vec(),
    }
}

/// Builds a transcript read with the terminal's exact provider identity and cursor.
pub(super) fn output_request(
    sandbox: &ProviderRef,
    terminal: &BackendTerminal,
    offset: u64,
    max_bytes: usize,
    wait: Duration,
) -> BackendOutputRequest {
    BackendOutputRequest {
        sandbox_provider_ref: sandbox.clone(),
        terminal_provider_ref: terminal.provider_ref.clone(),
        provider_log_path: terminal.provider_log_path.clone(),
        offset,
        max_bytes,
        provider_log_limit: LOG_LIMIT,
        wait,
    }
}

/// Checks that inspection preserved the ready terminal and its transcript path.
pub(super) fn assert_ready_inspection(terminal: &BackendTerminal, inspected: &BackendTerminal) {
    assert_eq!(inspected.state, TerminalState::Ready);
    assert!(
        inspected.provider_ref == terminal.provider_ref
            && inspected.provider_log_path == terminal.provider_log_path,
        "terminal inspection changed the identity or transcript path"
    );
}

/// Checks cursor accounting without formatting any transcript bytes.
pub(super) fn assert_cursors(output: &BackendTerminalOutput, offset: u64) {
    assert_eq!(output.next_offset, offset + output.bytes.len() as u64);
    assert!(output.next_offset <= output.total_size && !output.overflowed);
}

/// Reads new transcript ranges until shell output contains the marker.
pub(super) async fn wait_for_marker(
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
                .read_terminal(output_request(sandbox, terminal, offset, 4096, READ_WAIT))
                .await
                .stage("read terminal output")?;
            assert_cursors(&output, offset);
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
