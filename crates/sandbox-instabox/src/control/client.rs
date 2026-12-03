//! InstaBox control decoder over an injected HTTP transport.

use std::sync::Arc;

use async_trait::async_trait;
use sandbox_interface::OperationId;
use serde::de::DeserializeOwned;
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::{
        http::InstaboxHttpTransport,
        identifiers::valid_machine_id,
        request::{InstaboxHttpRequest, InstaboxRoute},
    },
};

use super::{
    account::{AccountDetails, AccountPlan, AllowedMachineSpec},
    acknowledgment,
    api::InstaboxControlApi,
    creation::{self, CreateMachineRequest},
    deletion, inventory,
    machine::{Machine, MachineMetadata},
    operation::{MachineLogOperation, MachineLogs, Operation},
    payload,
    snapshots::{self, Snapshot},
    transition::{self, Transition},
};

/// Typed control client with an injectable HTTPS transport.
pub struct ReqwestInstaboxControlApi {
    pub(super) transport: Arc<dyn InstaboxHttpTransport>,
}

impl ReqwestInstaboxControlApi {
    /// Constructs the control client over one validated transport.
    #[must_use]
    pub fn with_transport(transport: Arc<dyn InstaboxHttpTransport>) -> Self {
        Self { transport }
    }

    pub(super) async fn read<T: DeserializeOwned>(&self, route: InstaboxRoute) -> Result<T> {
        let response = self.transport.send(InstaboxHttpRequest::get(route)).await?;
        if response.status != 200 {
            return Err(acknowledgment::read_status(response.status));
        }
        payload::decode(&response.body)
    }
}

#[async_trait]
impl InstaboxControlApi for ReqwestInstaboxControlApi {
    async fn create_machine(&self, request: CreateMachineRequest) -> Result<Operation> {
        creation::create(self, request).await
    }

    async fn list_machines(&self, metadata: MachineMetadata) -> Result<Vec<Machine>> {
        inventory::list(self, metadata).await
    }

    async fn get_machine(&self, id_or_name: &str) -> Result<Machine> {
        let machine: Machine = self
            .read(InstaboxRoute::Machine(id_or_name.to_owned()))
            .await?;
        if !valid_machine_id(&machine.id) {
            return Err(Error::InvalidResponse);
        }
        Ok(machine)
    }

    async fn recent_machine_operations(&self, id: &str) -> Result<Vec<MachineLogOperation>> {
        let logs: MachineLogs = self.read(InstaboxRoute::MachineLogs(id.to_owned())).await?;
        if logs.machine_id != id {
            return Err(Error::InvalidResponse);
        }
        Ok(logs.operations)
    }

    async fn get_operation(&self, id: &str, wait: u8) -> Result<Operation> {
        let operation: Operation = self
            .read(InstaboxRoute::Operation {
                id: id.to_owned(),
                wait,
            })
            .await?;
        if operation.id != id || !valid_machine_id(&operation.machine_id) {
            return Err(Error::InvalidResponse);
        }
        Ok(operation)
    }

    async fn delete_machine(&self, id: &str) -> Result<()> {
        deletion::delete(self, id).await
    }

    async fn suspend_machine(&self, id: &str, deadline: Instant) -> Result<()> {
        transition::apply(self, id, deadline, Transition::Suspend).await
    }

    async fn resume_machine(&self, id: &str, deadline: Instant) -> Result<()> {
        transition::apply(self, id, deadline, Transition::Resume).await
    }

    async fn save_snapshot(
        &self,
        source: &str,
        name: &str,
        operation_id: OperationId,
    ) -> Result<Snapshot> {
        snapshots::create(self, source, name, operation_id).await
    }

    async fn list_snapshots(&self) -> Result<Vec<Snapshot>> {
        snapshots::list(self).await
    }

    async fn get_snapshot(&self, id: &str) -> Result<Snapshot> {
        self.read(InstaboxRoute::Snapshot(id.to_owned())).await
    }

    async fn delete_snapshot(&self, id: &str) -> Result<()> {
        snapshots::delete(self, id).await
    }

    async fn allowed_specs(&self) -> Result<Vec<AllowedMachineSpec>> {
        let details: AccountDetails = self.read(InstaboxRoute::Me).await?;
        details.billed_specs()
    }

    async fn account_plan(&self) -> Result<AccountPlan> {
        let details: AccountDetails = self.read(InstaboxRoute::Me).await?;
        details.billed_plan()
    }
}
