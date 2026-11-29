//! Canonical durable Boat terminal provider references.

use std::{fmt::Display, num::NonZeroU32, str::FromStr};

use sandbox_interface::{BackendTerminal, Error, ProviderRef, Result, TerminalId, TerminalState};
use uuid::Uuid;

use crate::{
    runtime::configured::terminals::TERMINAL_STORAGE, trusted_runtime::manifest::TerminalSelector,
};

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
                let pid = canonical(pid).ok_or_else(invalid)?;
                Self::from_record(id, pid, start, boot).ok_or_else(invalid)
            }
            _ => Err(invalid()),
        }
    }

    pub(super) fn from_record(id: &str, pid: u32, start: &str, boot: &str) -> Option<Self> {
        if pid > i32::MAX as u32 {
            return None;
        }
        canonical::<u64>(start)?;
        Some(Self {
            terminal_id: canonical(id)?,
            selector: TerminalSelector {
                boot_id: canonical::<Uuid>(boot)?,
                pid: NonZeroU32::new(pid)?,
                start: start.to_owned(),
            },
        })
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
        format!("{TERMINAL_STORAGE}/{}", self.log_name())
    }

    pub(super) fn log_name(&self) -> String {
        format!("{}.log", self.terminal_id)
    }
}

pub(super) fn canonical<T: FromStr + Display>(value: &str) -> Option<T> {
    value
        .parse::<T>()
        .ok()
        .filter(|parsed| parsed.to_string() == value)
}

pub(super) fn terminal_tag(prefix: &str, id: TerminalId) -> String {
    format!("{prefix}{id}")
}
