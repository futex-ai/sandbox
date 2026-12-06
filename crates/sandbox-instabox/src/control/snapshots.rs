//! Saved snapshot wire types and scoped control requests.

use std::fmt;

use sandbox_interface::{OperationId, SnapshotCaptureRefusal, TemporaryStartRefusalReason};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    error::{Error, Result},
    transport::{
        identifiers::{valid_machine_id, valid_snapshot_name},
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
    },
};

use super::{
    acknowledgment,
    client::ReqwestInstaboxControlApi,
    machine::MachineSpec,
    payload::{self, InstaboxProviderError},
    refusal,
};

const OPERATION_MARKER_PREFIX: &str = "sandbox-operation:";

/// Provider snapshot identity and status.
#[derive(Clone, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// Provider-assigned snapshot ID.
    pub id: String,
    /// Correlation name used during capture.
    pub name: String,
    /// Description stored during capture, when supplied.
    pub description: Option<String>,
    /// Provider ID of the machine that was captured.
    pub source_machine_id: String,
    /// State of the capture.
    pub status: SnapshotStatus,
    /// CPU and memory used when a create supplies no size, when available.
    pub default_spec: Option<MachineSpec>,
    /// Whether creates from the snapshot must use the default CPU and memory.
    pub size_locked: Option<bool>,
}

impl Snapshot {
    /// Checks for an operation marker during inventory or inspection.
    pub(crate) fn has_operation_marker(&self) -> bool {
        self.description
            .as_deref()
            .and_then(|description| description.strip_prefix(OPERATION_MARKER_PREFIX))
            .is_some_and(|value| value.parse::<OperationId>().is_ok())
    }

    /// Checks for the exact marker sent with this operation.
    pub(crate) fn has_operation_marker_for(&self, operation_id: OperationId) -> bool {
        self.description.as_deref() == Some(operation_marker(operation_id).as_str())
    }
}

impl fmt::Debug for Snapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Snapshot")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// State of a provider snapshot.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotStatus {
    /// The provider is still saving the snapshot.
    Pending,
    /// The snapshot can be restored.
    Ready,
    /// Capture failed and the snapshot can be cleaned up.
    Failed,
}

#[derive(Deserialize)]
struct SnapshotList {
    snapshots: Vec<Snapshot>,
}

#[derive(Serialize)]
struct CreateBody<'a> {
    name: &'a str,
    description: String,
}

fn operation_marker(operation_id: OperationId) -> String {
    format!("{OPERATION_MARKER_PREFIX}{operation_id}")
}

pub(super) async fn create(
    client: &ReqwestInstaboxControlApi,
    source: &str,
    name: &str,
    operation_id: OperationId,
) -> Result<Snapshot> {
    if !valid_machine_id(source) || !valid_snapshot_name(name) {
        return Err(Error::InvalidRequest);
    }
    let body = CreateBody {
        name,
        description: operation_marker(operation_id),
    };
    let Ok(body) = serde_json::to_vec(&body) else {
        return Err(Error::InvalidRequest);
    };
    let result = client
        .transport
        .send(InstaboxHttpRequest {
            method: InstaboxHttpMethod::Post,
            route: InstaboxRoute::MachineSnapshots(source.to_owned()),
            body: Some(body),
            idempotency_key: Some(operation_id.to_string()),
        })
        .await;
    let reply = match result {
        Ok(reply) => reply,
        Err(Error::InvalidRequest) => return Err(Error::InvalidRequest),
        Err(_) => return Err(Error::DeliveryAmbiguous),
    };
    if !matches!(reply.status, 201 | 202) {
        return Err(capture_rejection(
            reply.status,
            &reply.body,
            reply.retry_after.as_deref(),
        ));
    }
    match payload::decode(&reply.body) {
        Ok(snapshot) => Ok(snapshot),
        Err(_) => Err(Error::DeliveryAmbiguous),
    }
}

fn capture_rejection(status: u16, body: &[u8], header: Option<&str>) -> Error {
    let Some(error) = InstaboxProviderError::from_envelope(body) else {
        return Error::DeliveryAmbiguous;
    };
    if status == 429 && error.code == "quota_exceeded" {
        return Error::SnapshotCaptureRefused(SnapshotCaptureRefusal::Temporary {
            reason: TemporaryStartRefusalReason::UnspecifiedAccountQuota,
            retry: refusal::retry_timing(&error, header),
        });
    }
    match acknowledgment::confirmed_mutation_rejection(status, &error) {
        Some(Error::MachineNotRunning) => acknowledgment::mutation_status(status),
        Some(error) => error,
        None => Error::DeliveryAmbiguous,
    }
}

pub(super) async fn list(client: &ReqwestInstaboxControlApi) -> Result<Vec<Snapshot>> {
    let result: SnapshotList = client.read(InstaboxRoute::Snapshots).await?;
    Ok(result.snapshots)
}

pub(super) async fn delete(client: &ReqwestInstaboxControlApi, id: &str) -> Result<()> {
    let response = client
        .transport
        .send(InstaboxHttpRequest {
            method: InstaboxHttpMethod::Delete,
            route: InstaboxRoute::Snapshot(id.to_owned()),
            body: None,
            idempotency_key: Some(Uuid::new_v4().to_string()),
        })
        .await?;
    match response.status {
        204 | 404 => Ok(()),
        status => Err(acknowledgment::mutation_status(status)),
    }
}
