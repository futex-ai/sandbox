//! Typed InstaBox operation progress.

use std::fmt;

use serde::Deserialize;

use super::{machine::Machine, payload::InstaboxProviderError};

/// Progress of one provider control operation.
#[derive(Clone, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    /// Operation identity used for polling.
    pub id: String,
    /// Target machine identity.
    pub machine_id: String,
    /// Kind of change made by the provider.
    #[serde(rename = "type")]
    pub kind: OperationKind,
    /// Current operation state.
    pub state: OperationState,
    /// Provider progress text, when present.
    pub phase: Option<String>,
    /// Reason for an operation started by the provider, if supplied.
    pub trigger: Option<String>,
    /// Machine-readable error when the operation supplies one.
    pub error: Option<InstaboxProviderError>,
    /// Current machine data when the provider includes it.
    pub machine: Option<Machine>,
}

impl fmt::Debug for Operation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Operation")
            .field("kind", &self.kind)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// Change tracked by a provider operation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    /// Machine creation.
    Create,
    /// Machine start from stopped state.
    Start,
    /// Machine stop.
    Stop,
    /// Machine suspend.
    Suspend,
    /// Machine resume.
    Resume,
    /// Machine deletion.
    Delete,
    /// Restoration from a snapshot.
    Restore,
    /// Machine resize.
    Resize,
    /// Machine move to another host pool.
    Move,
    /// Live machine migration.
    Migrate,
}

/// Provider operation state.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OperationState {
    /// Waiting to run.
    Queued,
    /// In progress.
    Running,
    /// Finished successfully.
    Succeeded,
    /// Finished with a failure.
    Failed,
}
