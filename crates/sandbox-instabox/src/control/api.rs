//! Injectable object-safe InstaBox control operations.

use async_trait::async_trait;

use crate::error::Result;

use super::{
    account::AllowedMachineSpec,
    creation::CreateMachineRequest,
    machine::{Machine, MachineMetadata},
    operation::Operation,
};

/// InstaBox machine lifecycle and account operations.
#[unimock::unimock(api = InstaboxControlApiMock)]
#[async_trait]
pub trait InstaboxControlApi: Send + Sync {
    /// Sends one create after validation. An uncertain result requires recovery reads.
    async fn create_machine(&self, request: CreateMachineRequest) -> Result<Operation>;
    /// Reads bounded inventory with the supplied metadata filters.
    async fn list_machines(&self, metadata: MachineMetadata) -> Result<Vec<Machine>>;
    /// Reads a machine by provider ID or machine name.
    async fn get_machine(&self, id_or_name: &str) -> Result<Machine>;
    /// Reads operation progress with a wait from 0 to 30 whole seconds.
    async fn get_operation(&self, id: &str, wait: u8) -> Result<Operation>;
    /// Deletes the exact machine and confirms completion or terminal absence.
    async fn delete_machine(&self, id: &str) -> Result<()>;
    /// Reads the allowed machine specifications for the configured account.
    async fn allowed_specs(&self) -> Result<Vec<AllowedMachineSpec>>;
}
