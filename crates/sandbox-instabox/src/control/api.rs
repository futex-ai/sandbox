//! Injectable object-safe InstaBox control operations.

use async_trait::async_trait;
use sandbox_interface::OperationId;
use tokio::time::Instant;

use crate::error::Result;

use super::{
    account::AccountPlan,
    creation::CreateMachineRequest,
    logs::MachineLogs,
    machine::{Machine, MachineMetadata},
    operation::Operation,
    ports::{PortList, PortPublication},
    snapshots::Snapshot,
};

/// InstaBox machine lifecycle, saved snapshots, and account operations.
#[unimock::unimock(api = InstaboxControlApiMock)]
#[async_trait]
pub trait InstaboxControlApi: Send + Sync {
    /// Sends one create after validation. An uncertain result requires recovery reads.
    async fn create_machine(&self, request: CreateMachineRequest) -> Result<Operation>;
    /// Reads bounded inventory with the supplied metadata filters.
    async fn list_machines(&self, metadata: MachineMetadata) -> Result<Vec<Machine>>;
    /// Reads a machine by provider ID or machine name.
    async fn get_machine(&self, id_or_name: &str) -> Result<Machine>;
    /// Reads the recent operation log without waking the machine.
    async fn machine_logs(&self, id: &str) -> Result<MachineLogs>;
    /// Reads operation progress with a wait from 0 to 30 whole seconds.
    async fn get_operation(&self, id: &str, wait: u8) -> Result<Operation>;
    /// Suspends one machine and confirms operation completion by the deadline.
    async fn suspend_machine(&self, id: &str, deadline: Instant) -> Result<()>;
    /// Resumes one machine without Vault delivery and confirms completion by the deadline.
    async fn resume_machine(&self, id: &str, deadline: Instant) -> Result<()>;
    /// Deletes the exact machine and confirms completion or terminal absence.
    async fn delete_machine(&self, id: &str) -> Result<()>;
    /// Issues one snapshot create with the durable operation's idempotency key.
    async fn save_snapshot(
        &self,
        source: &str,
        name: &str,
        operation_id: OperationId,
    ) -> Result<Snapshot>;
    /// Reads the account's complete saved snapshot inventory.
    async fn list_snapshots(&self) -> Result<Vec<Snapshot>>;
    /// Reads one saved snapshot by ID.
    async fn get_snapshot(&self, id: &str) -> Result<Snapshot>;
    /// Deletes a saved snapshot or confirms its absence.
    async fn delete_snapshot(&self, id: &str) -> Result<()>;
    /// Lists the published ports of one machine.
    async fn list_ports(&self, id: &str) -> Result<PortList>;
    /// Publishes one private port or rotates its credential.
    async fn publish_port(
        &self,
        id: &str,
        port: u16,
        rotate_token: bool,
    ) -> Result<PortPublication>;
    /// Reads the plan facts for the account billed by the configured key.
    async fn account_plan(&self) -> Result<AccountPlan>;
}
