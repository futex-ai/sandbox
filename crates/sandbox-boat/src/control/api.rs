//! Injectable object-safe Boat control capability.

use async_trait::async_trait;

use crate::error::Result;

use super::{
    host::{BoatHostPortRequest, BoatHostPortResponse},
    network::BoatNetworkPolicy,
    stop::{BoatStopOperation, BoatStopRequest, BoatStopResponse},
    types::{
        BoatCreateSandbox, BoatLabels, BoatLimits, BoatResumeRequest, BoatResumeResponse,
        BoatSandbox, BoatSaveSnapshot, BoatSavedSnapshot, BoatUpdateSandboxRequest,
    },
};

/// Provider control operations. Implementations never replay an uncertain create.
#[unimock::unimock(api = BoatControlApiMock)]
#[async_trait]
pub trait BoatControlApi: Send + Sync {
    /// Dispatches one sandbox start without provider preflight.
    ///
    /// `CreateNotSent` preserves a failure before dispatch. `InvalidRequest`
    /// also proves that no create request was sent. Ambiguous delivery must
    /// never return either error.
    async fn create_sandbox(&self, request: BoatCreateSandbox) -> Result<BoatSandbox>;
    /// Reads bounded, paginated inventory with the supplied labels.
    async fn list_sandboxes(&self, labels: BoatLabels) -> Result<Vec<BoatSandbox>>;
    /// Reads one sandbox without extending its TTL.
    async fn get_sandbox(&self, id: &str) -> Result<BoatSandbox>;
    /// Registers a protected port for the exact sandbox.
    async fn host_port(
        &self,
        id: &str,
        request: BoatHostPortRequest,
    ) -> Result<BoatHostPortResponse>;
    /// Starts a stop that preserves the sandbox disk.
    async fn stop_sandbox(&self, id: &str, request: BoatStopRequest) -> Result<BoatStopResponse>;
    /// Reads one stop operation of the exact sandbox.
    async fn get_stop(&self, id: &str, stop_id: &str) -> Result<BoatStopOperation>;
    /// Resumes the exact sandbox with account environment data excluded.
    async fn resume_sandbox(
        &self,
        id: &str,
        request: BoatResumeRequest,
    ) -> Result<BoatResumeResponse>;
    /// Sets a bounded auto-stop timeout on the exact sandbox.
    async fn update_sandbox(
        &self,
        id: &str,
        request: BoatUpdateSandboxRequest,
    ) -> Result<BoatSandbox>;
    /// Reads the sandbox's effective network policy.
    async fn get_network_policy(&self, id: &str) -> Result<BoatNetworkPolicy>;
    /// Repeats sandbox DELETE until completion or terminal absence.
    /// Every transport request derives its confirmation from its own target.
    async fn delete_sandbox(&self, id: &str) -> Result<()>;
    /// Reads one exact saved-snapshot name.
    async fn get_snapshot(&self, name: &str) -> Result<BoatSavedSnapshot>;
    /// Lists saved snapshots by literal name prefix in provider order.
    async fn list_snapshots(&self, name_prefix: &str) -> Result<Vec<BoatSavedSnapshot>>;
    /// Dispatches one saved-snapshot capture.
    async fn save_snapshot(&self, request: BoatSaveSnapshot) -> Result<BoatSavedSnapshot>;
    /// Removes a saved snapshot with its dedicated acknowledgment.
    async fn delete_snapshot(&self, name: &str) -> Result<()>;
    /// Reads account-scoped advisory eligibility.
    async fn limits(&self) -> Result<BoatLimits>;
}
