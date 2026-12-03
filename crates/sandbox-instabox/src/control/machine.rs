//! Typed InstaBox machine responses.

use std::{collections::BTreeMap, fmt};

use serde::Deserialize;

/// Exact metadata labels stored on a machine and used to filter inventory.
pub type MachineMetadata = BTreeMap<String, String>;

/// Machine fields used at the control and runtime boundary.
#[derive(Clone, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    /// Provider machine ID.
    pub id: String,
    /// Machine name within the workspace.
    pub name: String,
    /// Provider lifecycle state.
    pub state: MachineState,
    /// Exact labels stored on the machine.
    pub metadata: MachineMetadata,
    /// Readiness and process preservation facts.
    pub runtime: MachineRuntime,
    /// Outbound policy, when the machine has one.
    pub network_policy: Option<MachineNetworkPolicy>,
    /// Whether legacy Vault delivery is enabled.
    pub vault: bool,
    /// Machine resource amounts.
    pub spec: MachineSpec,
    /// Original snapshot when the machine was created from a snapshot.
    pub snapshot: Option<MachineSnapshotRef>,
    /// Controller account used by the provider's runtime access.
    pub guest_user: String,
}

impl fmt::Debug for Machine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Machine")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// Provider lifecycle state of a machine.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MachineState {
    /// Machine creation is in progress.
    Creating,
    /// Start is in progress.
    Starting,
    /// The machine is running. Check runtime readiness separately.
    Running,
    /// Stop is in progress.
    Stopping,
    /// The machine is stopped.
    Stopped,
    /// Suspend is in progress.
    Suspending,
    /// The machine is suspended.
    Suspended,
    /// Resume is in progress.
    Resuming,
    /// Deletion is in progress.
    Deleting,
    /// The machine was deleted.
    Deleted,
    /// The machine reached an error state.
    Error,
}

/// Runtime access and preservation facts reported by the provider.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MachineRuntime {
    /// Whether the machine accepts runtime connections.
    pub ready: bool,
    /// Whether the previous start or resume preserved processes, if known.
    pub processes_preserved: Option<bool>,
}

/// Machine resource amounts returned by the provider.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct MachineSpec {
    /// Number of virtual CPUs.
    pub vcpus: u32,
    /// Memory in MiB.
    #[serde(rename = "memMiB")]
    pub mem_mib: u32,
    /// Persistent disk in GiB.
    #[serde(rename = "persistentDiskGiB")]
    pub persistent_disk_gib: u32,
}

/// Outbound network policy reported for a machine.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct MachineNetworkPolicy {
    /// Provider policy mode. The adapter retains no destination entries.
    pub outbound: NetworkOutbound,
}

/// Outbound policy modes.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum NetworkOutbound {
    /// The provider restricted outbound traffic.
    Restricted,
    /// The provider named open egress.
    Open,
}

/// Snapshot source identity reported for a machine.
#[derive(Clone, Deserialize, Eq, PartialEq)]
pub struct MachineSnapshotRef {
    /// Provider snapshot ID.
    pub id: String,
}

impl fmt::Debug for MachineSnapshotRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MachineSnapshotRef")
            .finish_non_exhaustive()
    }
}
