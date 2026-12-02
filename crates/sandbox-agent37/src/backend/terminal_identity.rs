//! Canonical provider references and transcript paths for durable terminals.

use sandbox_interface::{BackendTerminal, Error, ProviderRef, Result, TerminalId};

use crate::{
    runtime::terminal_storage,
    trusted_runtime::{
        manifest::TerminalSelector,
        terminal_record::{TerminalIdentity, TerminalRecord},
    },
};

const PROVIDER_PREFIX: &str = "agent37-pty-v1:";

/// Parses the exact version, terminal ID, and boot and process selector.
pub(super) fn parse(reference: &ProviderRef) -> Result<TerminalIdentity> {
    parse_fields(reference.as_str())
        .ok_or_else(|| Error::internal_message("invalid Agent37 terminal provider identity"))
}

fn parse_fields(reference: &str) -> Option<TerminalIdentity> {
    let mut fields = reference.strip_prefix(PROVIDER_PREFIX)?.split(':');
    let id = fields.next()?;
    let terminal_id = id.parse::<TerminalId>().ok()?;
    let selector = TerminalSelector::parse(fields.next()?, fields.next()?, fields.next()?)?;
    if terminal_id.to_string() != id || fields.next().is_some() {
        return None;
    }
    Some(TerminalIdentity {
        terminal_id,
        selector,
    })
}

/// Derives the only transcript path allowed for this terminal ID.
pub(super) fn log_path(identity: &TerminalIdentity) -> String {
    format!("{}/{}", terminal_storage(), identity.log_name())
}

/// Returns the durable provider reference and the recorded state.
pub(super) fn terminal(record: TerminalRecord) -> BackendTerminal {
    let identity = record.identity;
    let selector = &identity.selector;
    BackendTerminal {
        provider_ref: ProviderRef::new(format!(
            "{PROVIDER_PREFIX}{}:{}:{}:{}",
            identity.terminal_id, selector.pid, selector.start, selector.boot_id,
        )),
        provider_log_path: log_path(&identity),
        state: record.state,
    }
}
