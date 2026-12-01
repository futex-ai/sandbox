//! Record-aware terminal resolution through the trusted root loader.

use std::time::Duration;

use sandbox_interface::{Error, OperationId, ResourceKind, Result, TerminalId, TerminalState};
use sandbox_runtime_assets::trusted_runtime::{exit_codes, manifest::Manifest, terminal_record};
use tokio::time::Instant;

use crate::{
    runtime::configured::terminals::TerminalAccess,
    trusted_runtime::layout::{LAYOUT, TERMINAL_STORAGE},
};

use super::terminal_identity::TerminalIdentity;

pub(super) const IDENTITY_READ_LIMIT: Duration = Duration::from_secs(10);

pub(super) struct TerminalRecord {
    pub(super) identity: TerminalIdentity,
    pub(super) state: TerminalState,
}

pub(super) async fn resolve(
    access: &TerminalAccess,
    identity: &TerminalIdentity,
    prefix: &str,
    completion: Instant,
) -> Result<TerminalRecord> {
    read(
        access,
        identity.terminal_id,
        None,
        Some(identity),
        prefix,
        completion,
    )
    .await?
    .ok_or(Error::NotFound {
        resource: ResourceKind::Terminal,
    })
}

pub(super) async fn read(
    access: &TerminalAccess,
    terminal_id: TerminalId,
    operation_id: Option<OperationId>,
    expected: Option<&TerminalIdentity>,
    prefix: &str,
    completion: Instant,
) -> Result<Option<TerminalRecord>> {
    let completion = completion.min(Instant::now() + IDENTITY_READ_LIMIT);
    let output = access
        .helper(
            "terminal-identity",
            Manifest::TerminalIdentity {
                storage: TERMINAL_STORAGE.to_owned(),
                terminal_id,
                operation_id,
                expected: expected.map(|identity| identity.selector.clone()),
                tag_prefix: prefix.to_owned(),
            },
            completion,
        )
        .await?;
    if !output.normal {
        return Err(access.unavailable());
    }
    match output.exit_code {
        Some(exit_codes::NOT_FOUND) if output.stdout.is_empty() => Ok(None),
        Some(0) => {
            let Ok(record) = terminal_record::decode(
                &LAYOUT,
                &output.stdout,
                terminal_id,
                operation_id,
                expected.map(|identity| &identity.selector),
                prefix,
            ) else {
                return Err(invalid_record());
            };
            Ok(Some(TerminalRecord {
                identity: TerminalIdentity {
                    terminal_id,
                    selector: record.selector,
                },
                state: record.state,
            }))
        }
        Some(exit_codes::NOT_REGULAR | exit_codes::FAILED) => Err(invalid_record()),
        _ => Err(access.unavailable()),
    }
}

fn invalid_record() -> Error {
    Error::internal_message("Boat terminal identity record is invalid or conflicts")
}
