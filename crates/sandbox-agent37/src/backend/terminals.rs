//! Agent37 terminal capability and durable creation and recovery.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    BackendTerminalOutput, Error, FILE_TRANSFER_MAX_BYTES, ProviderRef, Result, SandboxTerminals,
};
use tokio::time::{Instant, sleep_until};

use crate::{
    runtime::{Attempt, TerminalTools},
    trusted_runtime::{manifest::Manifest, terminal_record::terminal_tag},
};

use super::{
    Agent37SandboxBackend,
    terminal_access::TerminalAccess,
    terminal_identity, terminal_operations, terminal_output,
    terminal_record::{Lookup, require_record},
};

/// Completion budget for a terminal operation without input staging or output polling.
pub(super) const COMMAND_BUDGET: Duration = Duration::from_secs(30);
const RECORD_POLL_INTERVAL: Duration = Duration::from_millis(100);

#[async_trait]
impl SandboxTerminals for Agent37SandboxBackend {
    async fn create_terminal(
        &self,
        request: BackendTerminalCreateRequest,
    ) -> Result<BackendTerminal> {
        validate_transcript_limit(request.provider_log_limit)?;
        let access = self
            .terminal_access(
                &request.sandbox_provider_ref,
                Instant::now() + COMMAND_BUDGET,
            )
            .await?;
        initialize(&access).await?;
        let lookup = Lookup::creation(request.terminal_id, request.operation_id);
        let cutoff = Lookup::cutoff(&access)?;
        let attempt = lookup.prepare(&access, cutoff).await?;
        let result = create(&access, request, &lookup, &attempt, cutoff).await;
        access.abandon(attempt).await;
        result
    }

    async fn recover_terminal_create(
        &self,
        request: BackendTerminalCreateRequest,
    ) -> Result<Option<BackendTerminal>> {
        validate_transcript_limit(request.provider_log_limit)?;
        let access = self
            .terminal_access(
                &request.sandbox_provider_ref,
                Instant::now() + COMMAND_BUDGET,
            )
            .await?;
        initialize(&access).await?;
        let lookup = Lookup::creation(request.terminal_id, request.operation_id);
        Ok(lookup
            .read_once(&access)
            .await?
            .map(terminal_identity::terminal))
    }

    async fn inspect_terminal(
        &self,
        sandbox: ProviderRef,
        terminal: ProviderRef,
    ) -> Result<BackendTerminal> {
        let identity = terminal_identity::parse(&terminal)?;
        let access = self
            .terminal_access(&sandbox, Instant::now() + COMMAND_BUDGET)
            .await?;
        let record = require_record(Lookup::existing(&identity).read_once(&access).await?)?;
        Ok(terminal_identity::terminal(record))
    }

    async fn read_terminal(&self, request: BackendOutputRequest) -> Result<BackendTerminalOutput> {
        terminal_output::read(self, request).await
    }

    async fn write_terminal(&self, request: BackendInputRequest) -> Result<()> {
        terminal_operations::write(self, request).await
    }

    async fn close_terminal(&self, sandbox: ProviderRef, terminal: ProviderRef) -> Result<()> {
        terminal_operations::close(self, sandbox, terminal).await
    }

    async fn clean_restored_terminals(&self, sandbox: ProviderRef) -> Result<()> {
        terminal_operations::clean_restored(self, sandbox).await
    }
}

async fn create(
    access: &TerminalAccess<'_>,
    request: BackendTerminalCreateRequest,
    lookup: &Lookup<'_>,
    identity_attempt: &Attempt,
    initial_cutoff: Instant,
) -> Result<BackendTerminal> {
    if let Some(record) = lookup
        .read(access, identity_attempt, initial_cutoff)
        .await?
    {
        return Ok(terminal_identity::terminal(record));
    }

    let cutoff = access.cutoff(access.deadline())?;
    let tag_prefix = access.tag_prefix();
    let launch = access
        .prepare(
            Manifest::TerminalSupervise {
                terminal_id: request.terminal_id,
                operation_id: request.operation_id,
                log_limit: request.provider_log_limit,
                cwd: request.cwd,
                tag_prefix: tag_prefix.to_owned(),
            },
            cutoff,
        )
        .await?;
    let tag = terminal_tag(tag_prefix, request.terminal_id);
    if let Err(error) = access.check_tools(TerminalTools::Shell, cutoff).await {
        access.abandon(launch).await;
        return Err(error);
    }
    access.result(launch.launch_terminal(&tag, cutoff).await)?;

    let cutoff = Lookup::cutoff(access)?;
    loop {
        if let Some(record) = lookup.read(access, identity_attempt, cutoff).await? {
            return Ok(terminal_identity::terminal(record));
        }
        let poll = Instant::now() + RECORD_POLL_INTERVAL;
        if poll >= cutoff {
            return Err(access.unavailable());
        }
        sleep_until(poll).await;
    }
}

async fn initialize(access: &TerminalAccess<'_>) -> Result<()> {
    let output = access
        .helper(Manifest::TerminalInit, "terminal-init")
        .await?;
    if !output.empty_success() {
        return Err(Error::internal_message(
            "Agent37 terminal storage initialization was not confirmed",
        ));
    }
    Ok(())
}

/// Rejects a transcript cap outside the shared file transfer bound.
pub(super) fn validate_transcript_limit(limit: usize) -> Result<()> {
    if limit > FILE_TRANSFER_MAX_BYTES {
        return Err(Error::InvalidLength {
            field: "provider_log_limit",
            minimum: 0,
            maximum: FILE_TRANSFER_MAX_BYTES,
        });
    }
    Ok(())
}
