//! Record-aware terminal resolution through the pinned root loader.

use std::time::Duration;

use sandbox_interface::{Error, OperationId, ResourceKind, Result, TerminalId};
use tokio::time::Instant;

use crate::{
    runtime::Attempt,
    trusted_runtime::{
        exit_codes::{FAILED, NOT_FOUND, NOT_REGULAR},
        manifest::{Manifest, TerminalSelector},
        terminal_record::{TerminalIdentity, TerminalRecord},
    },
};

use super::terminal_access::TerminalAccess;

/// Completion limit for a terminal identity read or a create's record polling.
const IDENTITY_READ_LIMIT: Duration = Duration::from_secs(10);

/// Identity fields that the manifest and the returned record must agree on.
pub(super) struct Lookup<'a> {
    terminal_id: TerminalId,
    operation_id: Option<OperationId>,
    expected: Option<&'a TerminalSelector>,
}

impl<'a> Lookup<'a> {
    /// Matches a terminal create with its original operation.
    pub(super) fn creation(terminal_id: TerminalId, operation_id: OperationId) -> Self {
        Self {
            terminal_id,
            operation_id: Some(operation_id),
            expected: None,
        }
    }

    /// Matches the boot and process selector in a known terminal provider reference.
    pub(super) fn existing(identity: &'a TerminalIdentity) -> Self {
        Self {
            terminal_id: identity.terminal_id,
            operation_id: None,
            expected: Some(&identity.selector),
        }
    }

    /// Sets a fresh identity completion limit inside the current operation.
    pub(super) fn cutoff(access: &TerminalAccess<'_>) -> Result<Instant> {
        access.cutoff(Instant::now() + IDENTITY_READ_LIMIT)
    }

    /// Binds an identity attempt to this lookup's exact record selector.
    pub(super) async fn prepare(
        &self,
        access: &TerminalAccess<'_>,
        cutoff: Instant,
    ) -> Result<Attempt> {
        access
            .prepare(
                Manifest::TerminalIdentity {
                    terminal_id: self.terminal_id,
                    operation_id: self.operation_id,
                    expected: self.expected.cloned(),
                    tag_prefix: access.tag_prefix().to_owned(),
                },
                cutoff,
            )
            .await
    }

    /// Reads the record once and closes its attempt.
    pub(super) async fn read_once(
        &self,
        access: &TerminalAccess<'_>,
    ) -> Result<Option<TerminalRecord>> {
        let cutoff = Self::cutoff(access)?;
        let attempt = self.prepare(access, cutoff).await?;
        let result = self.read(access, &attempt, cutoff).await;
        access.abandon(attempt).await;
        result
    }

    /// Reads and checks the record, allowing callers to poll with the same attempt.
    pub(super) async fn read(
        &self,
        access: &TerminalAccess<'_>,
        attempt: &Attempt,
        cutoff: Instant,
    ) -> Result<Option<TerminalRecord>> {
        let output = access.result(
            attempt
                .terminal_action("terminal-identity", None, cutoff)
                .await,
        )?;
        if !output.no_diagnostics() {
            return Err(access.unavailable());
        }
        match (output.exit_code, output.stdout.as_str()) {
            (NOT_FOUND, "") => Ok(None),
            (0, stdout) => attempt
                .decode_terminal_record(
                    stdout,
                    self.terminal_id,
                    self.operation_id,
                    self.expected,
                    access.tag_prefix(),
                )
                .map(Some)
                .ok_or_else(invalid_record),
            (NOT_REGULAR | FAILED, _) => Err(invalid_record()),
            _ => Err(access.unavailable()),
        }
    }
}

/// Requires the durable record for any operation on a known terminal.
pub(super) fn require_record(record: Option<TerminalRecord>) -> Result<TerminalRecord> {
    record.ok_or(Error::NotFound {
        resource: ResourceKind::Terminal,
    })
}

fn invalid_record() -> Error {
    Error::internal_message("Agent37 terminal identity record is invalid or conflicts")
}
