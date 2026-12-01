//! Mutations addressed to the verified terminal record and supervisor.

use std::time::Duration;

use sandbox_interface::{
    BackendInputRequest, Error, ProviderRef, ResourceKind, Result, TERMINAL_INPUT_MAX_BYTES,
    TerminalState,
};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes, manifest::Manifest, staged::StagedPayload,
};
use tokio::time::Instant;

use crate::{runtime::configured::BoatTrustedRuntime, trusted_runtime::layout::TERMINAL_STORAGE};

use super::{
    access_gate::ReservePolicy,
    configured::BoatSandboxBackend,
    terminal_identity::TerminalIdentity,
    terminal_record,
    terminals::{COMMAND_BUDGET, access, tag_prefix},
};

pub(super) async fn write(
    backend: &BoatSandboxBackend,
    request: BackendInputRequest,
) -> Result<()> {
    if request.input.len() > TERMINAL_INPUT_MAX_BYTES {
        return Err(Error::InputTooLarge {
            limit: TERMINAL_INPUT_MAX_BYTES,
        });
    }
    let identity = TerminalIdentity::parse(&request.terminal_provider_ref)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access = access(
        backend,
        &request.sandbox_provider_ref,
        completion,
        ReservePolicy::Idle,
    )
    .await?;
    let prefix = tag_prefix(backend);
    let record = terminal_record::resolve(&access, &identity, prefix, completion).await?;
    if record.state != TerminalState::Ready {
        return Err(Error::TerminalStateConflict {
            state: record.state,
        });
    }
    access
        .input(
            Manifest::TerminalInput {
                storage: TERMINAL_STORAGE.to_owned(),
                terminal_id: identity.terminal_id,
                expected: identity.selector,
                tag_prefix: prefix.to_owned(),
                payload: StagedPayload::new(&request.input),
            },
            request.input,
            completion,
        )
        .await
}

pub(super) async fn close(
    backend: &BoatSandboxBackend,
    sandbox: ProviderRef,
    reference: ProviderRef,
) -> Result<()> {
    let identity = TerminalIdentity::parse(&reference)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access = access(backend, &sandbox, completion, ReservePolicy::Idle).await?;
    let output = access
        .helper(
            "terminal-close",
            Manifest::TerminalClose {
                storage: TERMINAL_STORAGE.to_owned(),
                terminal_id: identity.terminal_id,
                expected: identity.selector,
                tag_prefix: tag_prefix(backend).to_owned(),
            },
            completion,
        )
        .await?;
    if BoatTrustedRuntime::helper_succeeded(&output) {
        return Ok(());
    }
    if output.normal && output.stdout.is_empty() && output.exit_code == Some(exit_codes::NOT_FOUND)
    {
        return Err(Error::NotFound {
            resource: ResourceKind::Terminal,
        });
    }
    Err(Error::internal_message(
        "Boat terminal close could not confirm the selector",
    ))
}

pub(super) async fn clean_restored(
    backend: &BoatSandboxBackend,
    sandbox: ProviderRef,
) -> Result<()> {
    let completion = Instant::now() + Duration::from_secs(300);
    let access = access(backend, &sandbox, completion, ReservePolicy::HelperDeadline).await?;
    let output = access
        .helper(
            "terminal-restore-cleanup",
            Manifest::TerminalRestoreCleanup {
                storage: TERMINAL_STORAGE.to_owned(),
                drive_directory: "/tmp/sandbox-drive".to_owned(),
                drive_mount: "/drives/me".to_owned(),
                tag_prefix: tag_prefix(backend).to_owned(),
            },
            completion,
        )
        .await?;
    if BoatTrustedRuntime::helper_succeeded(&output) {
        Ok(())
    } else {
        Err(Error::internal_message(
            "Boat restored terminal cleanup was not confirmed",
        ))
    }
}
