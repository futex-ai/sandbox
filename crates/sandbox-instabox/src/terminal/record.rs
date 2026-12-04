//! Resolves the expected terminal record and its supervisor selector.

use std::time::Duration;

use sandbox_interface::{Error, OperationId, ResourceKind, Result, TerminalId};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes,
    manifest::{Manifest, TerminalSelector},
    terminal_record::{self, TerminalIdentity, TerminalRecord},
};
use tokio::time::Instant;

use super::attempt::TerminalAccess;

/// Cap inspection, input verification, and post-launch polls at 20 s.
/// Allow 6 s for the bootstrap exec + 3 s for identity + 6 s cleanup reserve + 5 s margin.
pub(super) const IDENTITY_READ_LIMIT: Duration = Duration::from_secs(20);

pub(super) enum Query<'a> {
    Creation(TerminalId, OperationId),
    Known(&'a TerminalIdentity),
}

pub(super) async fn resolve(
    access: &TerminalAccess<'_>,
    identity: &TerminalIdentity,
    completion: Instant,
) -> Result<TerminalRecord> {
    let completion = completion.min(Instant::now() + IDENTITY_READ_LIMIT);
    read(access, Query::Known(identity), completion)
        .await?
        .ok_or(Error::NotFound {
            resource: ResourceKind::Terminal,
        })
}

/// Reads a record within the supplied completion deadline.
pub(super) async fn read(
    access: &TerminalAccess<'_>,
    query: Query<'_>,
    completion: Instant,
) -> Result<Option<TerminalRecord>> {
    let (terminal_id, operation_id, expected) = match query {
        Query::Creation(terminal_id, operation_id) => (terminal_id, Some(operation_id), None),
        Query::Known(identity) => (identity.terminal_id, None, Some(&identity.selector)),
    };
    let manifest = Manifest::TerminalIdentity {
        terminal_id,
        operation_id,
        expected: expected.cloned(),
        tag_prefix: access.prefix.to_owned(),
    };
    let output = access
        .helper("terminal-identity", manifest, completion)
        .await?;
    let Some(stdout) = output.normal_stdout() else {
        return Err(access.unavailable());
    };
    match (output.exit_code, stdout) {
        (exit_codes::NOT_FOUND, "") => Ok(None),
        (0, _) => decode(access, stdout, terminal_id, operation_id, expected).map(Some),
        (exit_codes::NOT_REGULAR | exit_codes::FAILED, _) => Err(invalid_record()),
        _ => Err(access.unavailable()),
    }
}

pub(super) fn decode(
    access: &TerminalAccess<'_>,
    stdout: &str,
    terminal_id: TerminalId,
    operation_id: Option<OperationId>,
    expected: Option<&TerminalSelector>,
) -> Result<TerminalRecord> {
    match terminal_record::decode(
        &access.layout()?,
        stdout,
        terminal_id,
        operation_id,
        expected,
        access.prefix,
    ) {
        Ok(record) => Ok(record),
        Err(_) => Err(invalid_record()),
    }
}

pub(super) fn invalid_record() -> Error {
    Error::internal_message("InstaBox terminal identity record is invalid or conflicts")
}
