//! Record-aware terminal resolution through the trusted root loader.

use std::time::Duration;

use sandbox_interface::{Error, OperationId, ResourceKind, Result, TerminalId, TerminalState};
use serde::Deserialize;
use tokio::time::Instant;

use crate::{
    runtime::configured::terminals::{TERMINAL_STORAGE, TerminalAccess},
    trusted_runtime::manifest::Manifest,
};

use super::terminal_identity::{TerminalIdentity, canonical, terminal_tag};

/// Includes the maximum stored record and the appended state field.
const IDENTITY_MAX_BYTES: usize = 1024 + 17;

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
                storage: TERMINAL_STORAGE,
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
        Some(44) if output.stdout.is_empty() => Ok(None),
        Some(0) => decode(&output.stdout, terminal_id, operation_id, expected, prefix).map(Some),
        Some(46 | 49) => Err(invalid_record()),
        _ => Err(access.unavailable()),
    }
}

fn decode(
    stdout: &str,
    terminal_id: TerminalId,
    operation_id: Option<OperationId>,
    expected: Option<&TerminalIdentity>,
    prefix: &str,
) -> Result<TerminalRecord> {
    if stdout.len() > IDENTITY_MAX_BYTES || !stdout.trim_start().starts_with('{') {
        return Err(invalid_record());
    }
    let Ok(wire) = serde_json::from_str::<Wire>(stdout) else {
        return Err(invalid_record());
    };
    let identity =
        TerminalIdentity::from_record(&wire.terminal_id, wire.pid, &wire.start, &wire.boot_id)
            .ok_or_else(invalid_record)?;
    let operation = canonical::<OperationId>(&wire.operation_id).ok_or_else(invalid_record)?;
    if identity.terminal_id != terminal_id
        || operation_id.is_some_and(|id| id != operation)
        || expected.is_some_and(|value| *value != identity)
        || wire.tag != terminal_tag(prefix, terminal_id)
    {
        return Err(invalid_record());
    }
    let state = match wire.state {
        State::Ready => TerminalState::Ready,
        State::Exited => TerminalState::Exited,
        State::Failed => TerminalState::Failed,
    };
    Ok(TerminalRecord { identity, state })
}

fn invalid_record() -> Error {
    Error::internal_message("Boat terminal identity record is invalid or conflicts")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    #[serde(rename = "schema")]
    _schema: Schema,
    pid: u32,
    start: String,
    boot_id: String,
    terminal_id: String,
    operation_id: String,
    tag: String,
    state: State,
}

#[derive(Deserialize)]
enum Schema {
    #[serde(rename = "sandbox-boat-terminal-identity-v1")]
    V1,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Ready,
    Exited,
    Failed,
}
