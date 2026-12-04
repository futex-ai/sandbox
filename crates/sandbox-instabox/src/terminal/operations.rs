//! Inspects and closes the selected record and removes restored terminal state.

use std::time::Duration;

use sandbox_interface::{BackendTerminal, Error, ProviderRef, ResourceKind, Result};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes, layout::DRIVE_PATHS, manifest::Manifest,
};
use tokio::time::Instant;

use crate::InstaboxSandboxBackend;

use super::{
    attempt::{COMMAND_BUDGET, TerminalAccess},
    identity,
    record::{self, IDENTITY_READ_LIMIT},
};

// Allow 6 s for access + 3 s for restore exec overhead + 3 s for staging cleanup.
// The other 288 s cover stopping supervisors and drive helpers and clearing their state.
const RESTORE_BUDGET: Duration = Duration::from_secs(300);

/// Returns the provider identity and current state of a known terminal.
pub(crate) async fn inspect(
    backend: &InstaboxSandboxBackend,
    sandbox: ProviderRef,
    reference: ProviderRef,
    prefix: &str,
) -> Result<BackendTerminal> {
    let identity = identity::parse(&reference)?;
    let completion = Instant::now() + IDENTITY_READ_LIMIT;
    let access = TerminalAccess::open(backend, &sandbox, prefix, completion).await?;
    let record = record::resolve(&access, &identity, completion).await?;
    access.terminal(record)
}

/// Stops the exact supervisor and keeps its record and transcript.
pub(crate) async fn close(
    backend: &InstaboxSandboxBackend,
    sandbox: ProviderRef,
    reference: ProviderRef,
    prefix: &str,
) -> Result<()> {
    let identity = identity::parse(&reference)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access = TerminalAccess::open(backend, &sandbox, prefix, completion).await?;
    let output = access
        .helper(
            "terminal-close",
            Manifest::TerminalClose {
                terminal_id: identity.terminal_id,
                expected: identity.selector,
                tag_prefix: prefix.to_owned(),
            },
            completion,
        )
        .await?;
    if output.succeeded() {
        return Ok(());
    }
    if output.quiet_exit() && output.exit_code == exit_codes::NOT_FOUND {
        return Err(Error::NotFound {
            resource: ResourceKind::Terminal,
        });
    }
    Err(Error::internal_message(
        "InstaBox terminal close could not confirm the selector",
    ))
}

/// Stops inherited supervisors and removes their storage and drive state.
pub(crate) async fn clean_restored(
    backend: &InstaboxSandboxBackend,
    sandbox: ProviderRef,
    prefix: &str,
) -> Result<()> {
    let completion = Instant::now() + RESTORE_BUDGET;
    let access = TerminalAccess::open(backend, &sandbox, prefix, completion).await?;
    let output = access
        .helper(
            "terminal-restore-cleanup",
            Manifest::TerminalRestoreCleanup {
                drive: DRIVE_PATHS,
                tag_prefix: prefix.to_owned(),
            },
            completion,
        )
        .await?;
    if !output.succeeded() {
        return Err(Error::internal_message(
            "InstaBox restored terminal cleanup was not confirmed",
        ));
    }
    Ok(())
}
