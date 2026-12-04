//! Resolves the expected terminal record and its supervisor selector.

use std::time::Duration;

use sandbox_interface::{Error, OperationId, ResourceKind, Result, TerminalId};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes,
    manifest::Manifest,
    terminal_record::{self, TerminalIdentity, TerminalRecord},
};
use tokio::time::Instant;

use super::attempt::TerminalAccess;

pub(super) const IDENTITY_READ_LIMIT: Duration = Duration::from_secs(10);

pub(super) enum Query<'a> {
    Creation(TerminalId, OperationId),
    Known(&'a TerminalIdentity),
}

pub(super) struct OutputWait {
    pub(super) offset: u64,
    pub(super) poll_until: Instant,
}

pub(super) async fn resolve(
    access: &TerminalAccess<'_>,
    identity: &TerminalIdentity,
    completion: Instant,
    wait: Option<OutputWait>,
) -> Result<TerminalRecord> {
    read(access, Query::Known(identity), completion, wait)
        .await?
        .ok_or(Error::NotFound {
            resource: ResourceKind::Terminal,
        })
}

pub(super) async fn read(
    access: &TerminalAccess<'_>,
    query: Query<'_>,
    completion: Instant,
    wait: Option<OutputWait>,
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
    let output = if let Some(wait) = wait {
        // A waiting identity read uses the output deadline and can wait up to 30 seconds.
        access
            .helper_with(manifest, completion, |attempt| {
                attempt.prepare_terminal_identity(wait.offset, wait.poll_until)
            })
            .await?
    } else {
        let completion = completion.min(Instant::now() + IDENTITY_READ_LIMIT);
        access
            .helper("terminal-identity", manifest, completion)
            .await?
    };
    let Some(stdout) = output.normal_stdout() else {
        return Err(access.unavailable());
    };
    match (output.exit_code, stdout) {
        (exit_codes::NOT_FOUND, "") => Ok(None),
        (0, _) => {
            match terminal_record::decode(
                &access.layout()?,
                stdout,
                terminal_id,
                operation_id,
                expected,
                access.prefix,
            ) {
                Ok(record) => Ok(Some(record)),
                Err(_) => Err(invalid_record()),
            }
        }
        (exit_codes::NOT_REGULAR | exit_codes::FAILED, _) => Err(invalid_record()),
        _ => Err(access.unavailable()),
    }
}

fn invalid_record() -> Error {
    Error::internal_message("InstaBox terminal identity record is invalid or conflicts")
}
