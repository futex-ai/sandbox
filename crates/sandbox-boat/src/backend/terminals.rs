//! Boat durable PTY creation, recovery, inspection, and dispatch.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    BackendTerminalOutput, Error, FILE_TRANSFER_MAX_BYTES, ProviderRef, Result, SandboxTerminals,
};
use sandbox_runtime_assets::trusted_runtime::{
    manifest::Manifest,
    terminal_record::{TerminalRecord, terminal_tag},
};
use tokio::time::{Instant, sleep_until};

use crate::{
    runtime::configured::{
        BoatTrustedRuntime,
        terminals::{TERMINATION_RESERVE, TerminalAccess},
    },
    trusted_runtime::layout::LAYOUT,
};

use super::{
    access_gate::ReservePolicy,
    configured::BoatSandboxBackend,
    mapping, terminal_identity, terminal_operations, terminal_output,
    terminal_record::{self, IDENTITY_READ_LIMIT},
};

pub(super) const COMMAND_BUDGET: Duration = Duration::from_secs(30);
const RECORD_POLL_INTERVAL: Duration = Duration::from_millis(100);

#[async_trait]
impl SandboxTerminals for BoatSandboxBackend {
    async fn create_terminal(
        &self,
        request: BackendTerminalCreateRequest,
    ) -> Result<BackendTerminal> {
        create(self, request).await
    }

    async fn recover_terminal_create(
        &self,
        request: BackendTerminalCreateRequest,
    ) -> Result<Option<BackendTerminal>> {
        recover(self, request).await
    }

    async fn inspect_terminal(
        &self,
        sandbox: ProviderRef,
        terminal: ProviderRef,
    ) -> Result<BackendTerminal> {
        let identity = terminal_identity::parse(&terminal)?;
        let completion = Instant::now() + IDENTITY_READ_LIMIT;
        let access = access(
            self,
            &sandbox,
            completion - TERMINATION_RESERVE,
            ReservePolicy::Idle,
        )
        .await?;
        let record =
            terminal_record::resolve(&access, &identity, tag_prefix(self), completion).await?;
        Ok(backend_terminal(record))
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
    backend: &BoatSandboxBackend,
    request: BackendTerminalCreateRequest,
) -> Result<BackendTerminal> {
    validate_transcript_limit(request.provider_log_limit)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access = access(
        backend,
        &request.sandbox_provider_ref,
        completion,
        ReservePolicy::Idle,
    )
    .await?;
    initialize(&access, completion).await?;
    let prefix = tag_prefix(backend);
    let id = request.terminal_id;
    let operation = Some(request.operation_id);
    if let Some(record) =
        terminal_record::read(&access, id, operation, None, prefix, completion).await?
    {
        return Ok(backend_terminal(record));
    }
    access
        .launch(
            Manifest::TerminalSupervise {
                terminal_id: id,
                operation_id: request.operation_id,
                log_limit: request.provider_log_limit,
                cwd: request.cwd,
                tag_prefix: prefix.to_owned(),
            },
            &terminal_tag(prefix, id),
            completion,
        )
        .await?;

    let completion = completion.min(Instant::now() + IDENTITY_READ_LIMIT);
    let cutoff = completion - TERMINATION_RESERVE;
    loop {
        if let Some(record) =
            terminal_record::read(&access, id, operation, None, prefix, completion).await?
        {
            return Ok(backend_terminal(record));
        }
        let poll = Instant::now() + RECORD_POLL_INTERVAL;
        if poll >= cutoff {
            return Err(access.unavailable());
        }
        sleep_until(poll).await;
    }
}

async fn recover(
    backend: &BoatSandboxBackend,
    request: BackendTerminalCreateRequest,
) -> Result<Option<BackendTerminal>> {
    validate_transcript_limit(request.provider_log_limit)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access = access(
        backend,
        &request.sandbox_provider_ref,
        completion,
        ReservePolicy::Idle,
    )
    .await?;
    initialize(&access, completion).await?;
    terminal_record::read(
        &access,
        request.terminal_id,
        Some(request.operation_id),
        None,
        tag_prefix(backend),
        completion,
    )
    .await
    .map(|record| record.map(backend_terminal))
}

fn backend_terminal(record: TerminalRecord) -> BackendTerminal {
    BackendTerminal {
        provider_ref: terminal_identity::encode(&record.identity),
        provider_log_path: record.identity.log_path(&LAYOUT),
        state: record.state,
    }
}

async fn initialize(access: &TerminalAccess, completion: Instant) -> Result<()> {
    let output = access
        .helper("terminal-init", Manifest::TerminalInit, completion)
        .await?;
    if !BoatTrustedRuntime::helper_succeeded(&output) {
        return Err(Error::internal_message(
            "Boat terminal storage initialization was not confirmed",
        ));
    }
    Ok(())
}

pub(super) async fn access(
    backend: &BoatSandboxBackend,
    sandbox: &ProviderRef,
    deadline: Instant,
    reservation: ReservePolicy,
) -> Result<TerminalAccess> {
    let runtime = backend
        .terminal_runtime
        .as_ref()
        .ok_or_else(|| mapping::backend_unavailable(backend.config.backend_id()))?;
    runtime
        .terminal_access(sandbox, deadline, reservation)
        .await
}

pub(super) fn tag_prefix(backend: &BoatSandboxBackend) -> &str {
    backend.config.runtime_conventions().terminal_tag_prefix()
}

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
