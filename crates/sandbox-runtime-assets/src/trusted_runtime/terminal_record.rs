//! Canonical terminal selection and durable record decoding.

use std::{
    fmt::{self, Display},
    num::NonZeroU32,
    str::FromStr,
};

use sandbox_interface::{OperationId, TerminalId, TerminalState};
use serde::{
    Deserialize, Deserializer,
    de::{EnumAccess, VariantAccess, Visitor},
};
use thiserror::Error;

use super::{layout::RuntimeLayout, manifest::TerminalSelector};

const STORED_RECORD_MAX_BYTES: usize = 1024;
/// Includes the maximum stored record and the appended state field.
const IDENTITY_MAX_BYTES: usize = STORED_RECORD_MAX_BYTES + 17;
/// Leaves room for four UUIDs, the full tag prefix, PID, start tick, and newline.
pub(super) const MAX_SCHEMA_BYTES: usize = STORED_RECORD_MAX_BYTES
    - r#"{"boot_id":"","operation_id":"","pid":,"schema":"","start":"","tag":"","terminal_id":""}"#
        .len()
    - (4 * 36 + 255 + 10 + 20 + 1);

/// Durable terminal ID and its process selector.
#[derive(Eq, PartialEq)]
pub struct TerminalIdentity {
    /// Stable terminal identifier.
    pub terminal_id: TerminalId,
    /// Boot and process identity from the stored record.
    pub selector: TerminalSelector,
}

impl TerminalIdentity {
    /// Returns the transcript filename used by the terminal supervisor.
    pub fn log_name(&self) -> String {
        format!("{}.log", self.terminal_id)
    }

    /// Returns the transcript path in the checked terminal storage directory.
    pub fn log_path(&self, layout: &RuntimeLayout<'_>) -> String {
        format!("{}/{}", layout.terminal_storage_path(), self.log_name())
    }
}

/// Terminal record contents that passed the requested identity checks.
pub struct TerminalRecord {
    /// Terminal and supervisor identity from the record.
    pub identity: TerminalIdentity,
    /// State reported by the trusted helper.
    pub state: TerminalState,
}

/// A terminal record that did not pass wire or identity checks.
#[derive(Debug, Error)]
pub enum RecordError {
    /// The helper returned a malformed record or a conflicting identity.
    #[error(
        "[sandbox-runtime-assets/terminal_record] invalid or conflicting terminal identity record"
    )]
    InvalidRecord,
}

/// Decodes the exact identity, operation, tag, and state reported by the helper.
pub fn decode(
    layout: &RuntimeLayout<'_>,
    stdout: &str,
    terminal_id: TerminalId,
    operation_id: Option<OperationId>,
    expected: Option<&TerminalSelector>,
    tag_prefix: &str,
) -> Result<TerminalRecord, RecordError> {
    if stdout.len() > IDENTITY_MAX_BYTES || !stdout.trim_start().starts_with('{') {
        return Err(RecordError::InvalidRecord);
    }
    let Ok(wire) = serde_json::from_str::<Wire>(stdout) else {
        return Err(RecordError::InvalidRecord);
    };
    let selector = TerminalSelector::from_fields(wire.pid, &wire.start, &wire.boot_id)
        .ok_or(RecordError::InvalidRecord)?;
    let operation =
        canonical::<OperationId>(&wire.operation_id).ok_or(RecordError::InvalidRecord)?;
    let observed_id = canonical(&wire.terminal_id).ok_or(RecordError::InvalidRecord)?;
    if wire.schema != layout.parameters().terminal_schema
        || observed_id != terminal_id
        || operation_id.is_some_and(|id| id != operation)
        || expected.is_some_and(|value| *value != selector)
        || wire.tag != terminal_tag(tag_prefix, terminal_id)
    {
        return Err(RecordError::InvalidRecord);
    }
    let state = match wire.state {
        State::Ready => TerminalState::Ready,
        State::Exited => TerminalState::Exited,
        State::Failed => TerminalState::Failed,
    };
    Ok(TerminalRecord {
        identity: TerminalIdentity {
            terminal_id: observed_id,
            selector,
        },
        state,
    })
}

impl TerminalSelector {
    /// Parses the canonical process identity from a provider reference.
    pub fn parse(pid: &str, start: &str, boot: &str) -> Option<Self> {
        Self::from_fields(canonical(pid)?, start, boot)
    }

    fn from_fields(pid: u32, start: &str, boot: &str) -> Option<Self> {
        if pid > i32::MAX as u32 {
            return None;
        }
        canonical::<u64>(start)?;
        Some(Self {
            boot_id: canonical(boot)?,
            pid: NonZeroU32::new(pid)?,
            start: start.to_owned(),
        })
    }
}

/// Builds the exact supervisor discovery tag for one terminal.
pub fn terminal_tag(prefix: &str, id: TerminalId) -> String {
    format!("{prefix}{id}")
}

fn canonical<T: FromStr + Display>(value: &str) -> Option<T> {
    value
        .parse::<T>()
        .ok()
        .filter(|parsed| parsed.to_string() == value)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    #[serde(deserialize_with = "schema_name")]
    schema: String,
    pid: u32,
    start: String,
    boot_id: String,
    terminal_id: String,
    operation_id: String,
    tag: String,
    state: State,
}

/// Reads the schema using the same unit-variant forms as a fixed schema enum.
fn schema_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    struct SchemaName;

    impl<'de> Visitor<'de> for SchemaName {
        type Value = String;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a terminal record schema ID")
        }

        fn visit_enum<A: EnumAccess<'de>>(self, access: A) -> Result<String, A::Error> {
            let (name, variant) = access.variant()?;
            variant.unit_variant()?;
            Ok(name)
        }
    }

    deserializer.deserialize_enum("Schema", &[], SchemaName)
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Ready,
    Exited,
    Failed,
}

#[cfg(test)]
#[path = "_tests_/terminal_record_tests.rs"]
mod terminal_record_tests;
