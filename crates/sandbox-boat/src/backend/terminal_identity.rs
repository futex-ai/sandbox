//! Canonical durable Boat terminal provider references.

use sandbox_interface::{BackendTerminal, Error, ProviderRef, Result, TerminalId, TerminalState};
use sandbox_runtime_assets::trusted_runtime::manifest::TerminalSelector;

use crate::trusted_runtime::layout::LAYOUT;

const PROVIDER_PREFIX: &str = "boat-pty-v1:";

/// Durable terminal identity and its atomic mutation selector.
#[derive(Eq, PartialEq)]
pub(super) struct TerminalIdentity {
    pub(super) terminal_id: TerminalId,
    pub(super) selector: TerminalSelector,
}

impl TerminalIdentity {
    pub(super) fn parse(reference: &ProviderRef) -> Result<Self> {
        let invalid = || Error::internal_message("invalid Boat terminal provider identity");
        let mut fields = reference
            .as_str()
            .strip_prefix(PROVIDER_PREFIX)
            .ok_or_else(invalid)?
            .split(':');
        match (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) {
            (Some(id), Some(pid), Some(start), Some(boot), None) => {
                let terminal_id = id
                    .parse::<TerminalId>()
                    .ok()
                    .filter(|value| value.to_string() == id)
                    .ok_or_else(invalid)?;
                let selector = TerminalSelector::parse(pid, start, boot).ok_or_else(invalid)?;
                Ok(Self {
                    terminal_id,
                    selector,
                })
            }
            _ => Err(invalid()),
        }
    }

    pub(super) fn terminal(&self, state: TerminalState) -> BackendTerminal {
        let selector = &self.selector;
        BackendTerminal {
            provider_ref: ProviderRef::new(format!(
                "{PROVIDER_PREFIX}{}:{}:{}:{}",
                self.terminal_id, selector.pid, selector.start, selector.boot_id,
            )),
            provider_log_path: self.log_path(),
            state,
        }
    }

    pub(super) fn log_path(&self) -> String {
        format!("{}/{}", LAYOUT.terminal_storage_path(), self.log_name())
    }

    pub(super) fn log_name(&self) -> String {
        format!("{}.log", self.terminal_id)
    }
}
