//! Verified terminal input, idempotent close, and restored cleanup.

use std::time::Duration;

use sandbox_interface::{
    BackendInputRequest, Error, ProviderRef, ResourceKind, Result, TERMINAL_INPUT_MAX_BYTES,
    TerminalState,
};
use tokio::time::Instant;

use crate::{
    runtime::{
        Attempt, TERMINAL_ACTION_BUSY, TERMINAL_RESTORE_DRIVE_PATHS, TERMINAL_STAGE_CHUNK,
        TerminalTools,
    },
    transport::dispatch::ExecDispatch,
    trusted_runtime::{
        exit_codes::{
            FAILED, NOT_FOUND, NOT_REGULAR, STAGED_PAYLOAD_INVALID, TERMINAL_INPUT_ACK,
            TERMINAL_INPUT_EXPIRED,
        },
        manifest::Manifest,
        staged::StagedPayload,
    },
};

use super::{
    Agent37SandboxBackend,
    terminal_access::TerminalAccess,
    terminal_identity,
    terminal_record::{Lookup, require_record},
    terminals::COMMAND_BUDGET,
};

const INPUT_MAX_BUDGET_MS: u128 = 27_000;
const INPUT_REPLY_RESERVE: Duration = Duration::from_secs(1);
const RESTORE_CLEANUP_BUDGET: Duration = Duration::from_secs(300);

/// Stages input only for a ready terminal and confirms the exact acknowledgment.
pub(super) async fn write(
    backend: &Agent37SandboxBackend,
    request: BackendInputRequest,
) -> Result<()> {
    if request.input.len() > TERMINAL_INPUT_MAX_BYTES {
        return Err(Error::InputTooLarge {
            limit: TERMINAL_INPUT_MAX_BYTES,
        });
    }
    let identity = terminal_identity::parse(&request.terminal_provider_ref)?;
    let chunks = request.input.len().div_ceil(TERMINAL_STAGE_CHUNK);
    let deadline = Instant::now() + COMMAND_BUDGET + Duration::from_secs(chunks as u64);
    let access = backend
        .terminal_access(&request.sandbox_provider_ref, deadline)
        .await?;
    let record = require_record(Lookup::existing(&identity).read_once(&access).await?)?;
    if record.state != TerminalState::Ready {
        return Err(Error::TerminalStateConflict {
            state: record.state,
        });
    }

    let cutoff = access.cutoff(access.deadline())?;
    let attempt = access
        .prepare(
            Manifest::TerminalInput {
                terminal_id: identity.terminal_id,
                expected: identity.selector,
                tag_prefix: access.tag_prefix().to_owned(),
                payload: StagedPayload::new(&[]),
            },
            cutoff,
        )
        .await?;
    let result = deliver(&access, &attempt, &request.input, cutoff).await;
    access.abandon(attempt).await;
    result
}

async fn deliver(
    access: &TerminalAccess<'_>,
    attempt: &Attempt,
    input: &[u8],
    cutoff: Instant,
) -> Result<()> {
    let keyed_digest = access.result(attempt.stage_terminal_input(input, cutoff).await)?;
    let budget_ms = cutoff
        .saturating_duration_since(Instant::now())
        .saturating_sub(INPUT_REPLY_RESERVE)
        .as_millis()
        .min(INPUT_MAX_BUDGET_MS);
    if budget_ms == 0 {
        return Err(access.unavailable());
    }
    let dispatch = ExecDispatch::default();
    let output = match attempt
        .terminal_input(budget_ms, &keyed_digest, cutoff, &dispatch)
        .await
    {
        Ok(output) if output.no_diagnostics() => output,
        Err(error) if !dispatch.may_have_sent() => return access.result(Err(error)),
        _ => return Err(Error::DeliveryUnknown),
    };
    match (output.exit_code, output.stdout.as_str()) {
        (0, TERMINAL_INPUT_ACK) => Ok(()),
        (NOT_FOUND, "") => Err(Error::NotFound {
            resource: ResourceKind::Terminal,
        }),
        (NOT_REGULAR | FAILED, "") => Err(Error::internal_message(
            "Agent37 terminal input was refused",
        )),
        (STAGED_PAYLOAD_INVALID | TERMINAL_INPUT_EXPIRED | TERMINAL_ACTION_BUSY, "") => {
            Err(access.unavailable())
        }
        _ => Err(Error::DeliveryUnknown),
    }
}

/// Closes the selected supervisor and leaves its record and transcript available.
pub(super) async fn close(
    backend: &Agent37SandboxBackend,
    sandbox: ProviderRef,
    reference: ProviderRef,
) -> Result<()> {
    let identity = terminal_identity::parse(&reference)?;
    let access = backend
        .terminal_access(&sandbox, Instant::now() + COMMAND_BUDGET)
        .await?;
    let output = access
        .helper(
            Manifest::TerminalClose {
                terminal_id: identity.terminal_id,
                expected: identity.selector,
                tag_prefix: access.tag_prefix().to_owned(),
            },
            "terminal-close",
        )
        .await?;
    if output.empty_success() {
        return Ok(());
    }
    if output.exit_code == NOT_FOUND && output.stdout.is_empty() && output.no_diagnostics() {
        return Err(Error::NotFound {
            resource: ResourceKind::Terminal,
        });
    }
    Err(Error::internal_message(
        "Agent37 terminal close could not confirm the selector",
    ))
}

/// Removes inherited terminal state through the pinned root action.
pub(super) async fn clean_restored(
    backend: &Agent37SandboxBackend,
    sandbox: ProviderRef,
) -> Result<()> {
    let access = backend
        .terminal_access(&sandbox, Instant::now() + RESTORE_CLEANUP_BUDGET)
        .await?;
    let cutoff = access.cutoff(access.deadline())?;
    access
        .check_tools(TerminalTools::RestoredCleanup, cutoff)
        .await?;
    let output = access
        .helper(
            Manifest::TerminalRestoreCleanup {
                drive: TERMINAL_RESTORE_DRIVE_PATHS,
                tag_prefix: access.tag_prefix().to_owned(),
            },
            "terminal-restore-cleanup",
        )
        .await?;
    if !output.empty_success() {
        return Err(Error::internal_message(
            "Agent37 restored terminal cleanup was not confirmed",
        ));
    }
    Ok(())
}
