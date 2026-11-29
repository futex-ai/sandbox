//! Independent durable terminal conformance probe.

use std::time::Duration;

use uuid::Uuid;

use crate::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    Error, OperationId, ProviderRef, ResourceOwner, Result, SandboxLifecycle, SandboxLifetime,
    SandboxTerminals, TerminalId, TerminalState,
    conformance::sandbox_request,
    conformance_resources::{ConformanceResources, TokioRecoverySleeper, finish},
};

const LOG_LIMIT: usize = 2 * 1024 * 1024;
const INPUT: &[u8] = b"printf '%s%s\\n' 'terminal-' 'conformance-ready'\n";
const OUTPUT: &[u8] = b"terminal-conformance-ready";

/// Creates and recovers a sandbox and a terminal for the selected lifetime.
/// The probe checks identity and input/output, then closes and destroys its resources.
pub async fn exercise_terminals(
    lifecycle: &dyn SandboxLifecycle,
    terminals: &dyn SandboxTerminals,
    profile: &str,
    lifetime: SandboxLifetime,
) -> Result<()> {
    let mut resources = ConformanceResources::new(&TokioRecoverySleeper);
    let outcome = async {
        let owner = ResourceOwner::agent(Uuid::now_v7(), Uuid::now_v7());
        let sandbox = resources
            .create_sandbox(lifecycle, sandbox_request(owner, profile, None, lifetime))
            .await?
            .provider_ref;
        let request = BackendTerminalCreateRequest {
            terminal_id: TerminalId::new(),
            operation_id: OperationId::new(),
            sandbox_provider_ref: sandbox.clone(),
            cwd: None,
            provider_log_limit: LOG_LIMIT,
        };
        let terminal = terminals.create_terminal(request.clone()).await?;
        resources.track_terminal(terminals, &sandbox, &terminal.provider_ref);
        let recovered = terminals
            .recover_terminal_create(request)
            .await?
            .ok_or_else(|| Error::internal_message("backend did not recover a created terminal"))?;
        resources.track_terminal(terminals, &sandbox, &recovered.provider_ref);
        let inspected = terminals
            .inspect_terminal(sandbox.clone(), terminal.provider_ref.clone())
            .await?;
        if recovered != terminal || inspected != terminal || terminal.state != TerminalState::Ready
        {
            return Err(Error::internal_message(
                "backend did not preserve ready terminal identity",
            ));
        }
        terminals
            .write_terminal(BackendInputRequest {
                sandbox_provider_ref: sandbox.clone(),
                terminal_provider_ref: terminal.provider_ref.clone(),
                input: INPUT.to_vec(),
            })
            .await?;
        match tokio::time::timeout(
            Duration::from_secs(15),
            await_echo(terminals, sandbox, terminal),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(Error::internal_message(
                "backend terminal output did not arrive",
            )),
        }
    }
    .await;
    finish(outcome, resources.cleanup().await)
}

async fn await_echo(
    terminals: &dyn SandboxTerminals,
    sandbox: ProviderRef,
    terminal: BackendTerminal,
) -> Result<()> {
    let mut received = Vec::new();
    loop {
        let offset = received.len() as u64;
        let output = terminals
            .read_terminal(BackendOutputRequest {
                sandbox_provider_ref: sandbox.clone(),
                terminal_provider_ref: terminal.provider_ref.clone(),
                provider_log_path: terminal.provider_log_path.clone(),
                offset,
                max_bytes: 4096,
                provider_log_limit: LOG_LIMIT,
                wait: Duration::from_secs(1),
            })
            .await?;
        if output.next_offset != offset.saturating_add(output.bytes.len() as u64)
            || output.next_offset > output.total_size
            || output.total_size > LOG_LIMIT as u64
        {
            return Err(Error::internal_message(
                "backend terminal reported inconsistent output cursors",
            ));
        }
        received.extend(output.bytes);
        if received.windows(OUTPUT.len()).any(|bytes| bytes == OUTPUT) {
            return Ok(());
        }
        if output.state != TerminalState::Ready || output.overflowed {
            return Err(Error::internal_message(
                "backend terminal ended before producing probe output",
            ));
        }
        tokio::task::yield_now().await;
    }
}
