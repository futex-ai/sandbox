//! One-mutation machine creation and exact wire fields.

use std::fmt;

use sandbox_interface::OperationId;
use serde::Serialize;

use crate::{
    error::{Error, Result},
    size::InstaboxSize,
    transport::{
        identifiers::{valid_machine_id, valid_operation_id},
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
    },
};

use super::{
    client::ReqwestInstaboxControlApi,
    machine::MachineMetadata,
    operation::{Operation, OperationKind, OperationState},
    payload::{self, InstaboxProviderError},
    refusal,
};

/// Validated machine creation parameters.
#[derive(Clone)]
pub struct CreateMachineRequest {
    /// Durable consumer operation used as the idempotency key.
    pub(crate) operation_id: OperationId,
    /// Provider name derived from the operation.
    pub(crate) name: String,
    /// Template or saved snapshot to boot.
    pub(crate) source: MachineSource,
    /// CPU and memory to send when the request selects a size.
    pub(crate) size: Option<InstaboxSize>,
    /// Idle time before suspend. Zero disables idle suspend for a one-shot machine.
    pub(crate) auto_suspend_after_seconds: u32,
    /// Provider deletion deadline in seconds for a one-shot machine.
    pub(crate) delete_after_seconds: Option<u32>,
    /// Create identity stored as provider metadata.
    pub(crate) metadata: MachineMetadata,
}

impl fmt::Debug for CreateMachineRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CreateMachineRequest")
            .finish_non_exhaustive()
    }
}

/// One source for the provider machine.
#[derive(Clone)]
pub(crate) enum MachineSource {
    /// Configured template ID, with its optional version.
    Template(String),
    /// Selected saved snapshot ID.
    Snapshot(String),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateBody<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    template_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snapshot_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vcpus: Option<u32>,
    #[serde(rename = "memMiB", skip_serializing_if = "Option::is_none")]
    mem_mib: Option<u32>,
    fail_fast: bool,
    auto_suspend_after_seconds: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_run_minutes: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    delete_after_seconds: Option<u32>,
    vault: bool,
    secrets: [(); 0],
    metadata: &'a MachineMetadata,
}

impl CreateMachineRequest {
    fn http_request(&self) -> Result<InstaboxHttpRequest> {
        let (template_id, snapshot_id) = match &self.source {
            MachineSource::Template(id) => (Some(id.as_str()), None),
            MachineSource::Snapshot(id) => (None, Some(id.as_str())),
        };
        let body = CreateBody {
            name: &self.name,
            template_id,
            snapshot_id,
            vcpus: self.size.map(InstaboxSize::vcpus),
            mem_mib: self.size.map(InstaboxSize::mem_mib),
            fail_fast: true,
            auto_suspend_after_seconds: self.auto_suspend_after_seconds,
            max_run_minutes: self.delete_after_seconds.map(|_| -1),
            delete_after_seconds: self.delete_after_seconds,
            vault: false,
            secrets: [],
            metadata: &self.metadata,
        };
        let Ok(bytes) = serde_json::to_vec(&body) else {
            return Err(Error::InvalidRequest);
        };
        Ok(InstaboxHttpRequest {
            method: InstaboxHttpMethod::Post,
            route: InstaboxRoute::CreateMachine,
            body: Some(bytes),
            idempotency_key: Some(self.operation_id.to_string()),
        })
    }
}

pub(super) async fn create(
    client: &ReqwestInstaboxControlApi,
    request: CreateMachineRequest,
) -> Result<Operation> {
    let response = client.transport.send(request.http_request()?).await?;
    if response.status != 202 {
        if let Some(error) = InstaboxProviderError::from_envelope(&response.body) {
            if matches!(response.status, 400 | 403) && error.code == "spec_not_allowed" {
                return Err(Error::SpecNotAllowed {
                    status: response.status,
                });
            }
            if let Some(refusal) =
                refusal::start_refusal(response.status, &error, response.retry_after.as_deref())
            {
                return Err(Error::StartRefused { refusal });
            }
        }
        return Err(Error::DeliveryAmbiguous);
    }
    let Ok(operation) = payload::decode::<Operation>(&response.body) else {
        return Err(Error::DeliveryAmbiguous);
    };
    if operation.kind != OperationKind::Create
        || operation.state == OperationState::Failed
        || !valid_machine_id(&operation.machine_id)
        || !valid_operation_id(&operation.id)
    {
        return Err(Error::DeliveryAmbiguous);
    }
    Ok(operation)
}
