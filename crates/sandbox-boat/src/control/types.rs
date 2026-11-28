//! Typed Boat request, inventory, and resource data.

use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use super::stop::BoatStopOperation;

/// Stable labels preserved through Boat create, inspection, and inventory.
pub type BoatLabels = BTreeMap<String, String>;

/// Fully validated disposable create payload.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatCreateSandbox {
    /// Published Boat machine type.
    #[serde(rename = "type")]
    pub machine_type: String,
    /// Positive bounded one-shot timeout.
    pub ttl_seconds: u32,
    /// Excludes account credentials and account environment data.
    pub no_env: bool,
    /// Disables automatic snapshot capture.
    pub snapshots: bool,
    /// Disables retained monitoring data.
    pub monitoring: bool,
    /// Exact durable request identity.
    pub labels: BoatLabels,
    /// Exact saved-snapshot name or secret share reference, when restoring.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Durable create operation, sent only in the idempotency header.
    #[serde(skip)]
    pub operation: String,
}

/// Provider sandbox fields used by supported capabilities.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatSandbox {
    /// Validated public Boat sandbox identity.
    pub id: String,
    /// Typed provider lifecycle state.
    pub state: BoatSandboxState,
    /// Labels are absent on older or terminal provider records.
    #[serde(default)]
    pub labels: BoatLabels,
    /// Current machine size, when the provider supplies it.
    #[serde(rename = "type")]
    pub machine_type: Option<String>,
    /// Provider auto-stop timeout, when supplied.
    pub ttl_seconds: Option<u32>,
    /// Whether this source can be captured.
    pub snapshots: Option<bool>,
    /// Whether monitoring is enabled.
    pub monitoring: Option<bool>,
    /// Stable routing label, when assigned.
    pub subdomain: Option<String>,
    /// Provider timestamp for the next auto-stop, when scheduled.
    pub archive_after: Option<String>,
    /// Most recent requested stop, if there is one.
    pub stop: Option<BoatStopOperation>,
    /// Provider timestamp for deletion of the retained disk data, if expired.
    pub data_expired_at: Option<String>,
    /// Whether the sandbox still holds its creator's personal logins.
    pub holds_creator_logins: Option<bool>,
}

impl fmt::Debug for BoatSandbox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoatSandbox")
            .field("state", &self.state)
            .field("ttl_seconds", &self.ttl_seconds)
            .field("snapshots", &self.snapshots)
            .field("holds_creator_logins", &self.holds_creator_logins)
            .finish_non_exhaustive()
    }
}

/// Options for a resume that keeps the existing disk.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatResumeRequest {
    /// Must be true to withhold account secrets and environment data.
    pub no_env: bool,
    /// Positive bounded auto-stop timeout for the resumed sandbox.
    pub ttl_seconds: u32,
}

/// Acknowledgment or definite state refusal for a resume.
#[derive(Clone, Debug, Deserialize)]
pub struct BoatResumeResponse {
    /// Progress or a definite state conflict when Boat answered.
    pub status: BoatResumeStatus,
    /// Updated sandbox, when present.
    pub sandbox: Option<BoatSandbox>,
}

/// Outcome identified in a Boat resume answer.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatResumeStatus {
    /// Resume started on a new machine.
    Resuming,
    /// The machine was running when Boat answered.
    Running,
    /// Boat refused to resume while a stop was still in progress.
    #[serde(skip_deserializing)]
    SandboxStopping,
    /// Boat refused to resume because the retained disk expired.
    #[serde(skip_deserializing)]
    SnapshotDataExpired,
}

/// Withholds changes to fields other than the sandbox auto-stop timeout.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatUpdateSandboxRequest {
    /// Positive bounded auto-stop timeout.
    pub ttl_seconds: u32,
}

/// Boat sandbox states, including terminal cancelled creates.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatSandboxState {
    /// Request initialization.
    Init,
    /// Machine allocation.
    Provisioning,
    /// Allocated machine initialization.
    Provisioned,
    /// Source data restoration.
    Cloning,
    /// Workload can run.
    Ready,
    /// Workload has no current activity.
    Idle,
    /// Workload has current activity.
    Running,
    /// Provider stop is in progress.
    Archiving,
    /// Workload stopped and snapshots-disabled disk is lost.
    Archived,
    /// Provider runtime failure.
    Error,
    /// Terminal cancelled allocation.
    Cancelled,
}

/// Initial saved-snapshot mutation.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatSaveSnapshot {
    /// Caller-owned capture-enabled source.
    pub sandbox_id: String,
    /// Stable unique correlation name owned by this operation.
    pub name: String,
}

/// Saved snapshot independent of the source's subsequent lifetime.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatSavedSnapshot {
    /// Exact saved-snapshot name used for restoration.
    pub name: String,
    /// Capture completion status.
    pub status: BoatSavedSnapshotStatus,
    /// Exact source sandbox identity.
    pub source_sandbox_id: String,
}

/// Saved capture completion state.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatSavedSnapshotStatus {
    /// Capture has not completed.
    Saving,
    /// Capture can be restored.
    Ready,
    /// Capture failed permanently.
    Failed,
}

/// Advisory size eligibility for the configured account.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatLimits {
    /// Current size eligibility. This contains no full price catalogue.
    pub machine_types: Vec<BoatMachineType>,
}

/// One provider machine type eligibility record.
#[derive(Clone, Deserialize)]
pub struct BoatMachineType {
    /// Provider machine name.
    #[serde(rename = "type")]
    pub machine_type: String,
    /// Account eligibility, independent of current free capacity.
    pub available: bool,
    /// Provider explanation when unavailable.
    pub reason: Option<String>,
}
