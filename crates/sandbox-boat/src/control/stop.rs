//! Boat archival requests and stop operation records.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    transport::request::{BoatHttpMethod, BoatHttpRequest, BoatRoute, valid_stop_id},
};

use super::{acknowledgment, client::ReqwestBoatControlApi, payload, types::BoatSandbox};

/// Stop options. An empty object requests a stop that preserves disk data.
#[derive(Clone, Copy, Default, Serialize)]
pub struct BoatStopRequest {}

/// Provider acknowledgment of a stop.
#[derive(Clone, Debug, Deserialize)]
pub struct BoatStopResponse {
    /// Sandbox status when Boat answered.
    pub status: BoatStopResponseStatus,
    /// Updated sandbox, when present.
    pub sandbox: Option<BoatSandbox>,
    /// Stop operation, when Boat reports one.
    pub operation: Option<BoatStopOperation>,
    /// Whether the stop discarded changes since its last snapshot.
    pub forced: Option<bool>,
}

/// Status in a stop acknowledgment.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatStopResponseStatus {
    /// The stop is in progress.
    Archiving,
    /// The sandbox is already stopped.
    Archived,
}

/// Boat's stop record.
#[derive(Clone, Deserialize)]
pub struct BoatStopOperation {
    /// Stable stop identifier. Embedded stop summaries can omit it.
    pub id: Option<String>,
    /// Status of the stop operation.
    pub status: BoatStopStatus,
    /// Whether the stop discarded changes since its last snapshot.
    pub forced: Option<bool>,
}

impl fmt::Debug for BoatStopOperation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoatStopOperation")
            .field("status", &self.status)
            .field("forced", &self.forced)
            .finish_non_exhaustive()
    }
}

/// Progress of the stop operation in Boat.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatStopStatus {
    /// Accepted and in progress.
    Pending,
    /// The last attempt failed. Boat will retry archival.
    Failing,
    /// The sandbox stopped and the disk was archived.
    Completed,
    /// A resume ended this stop before it completed.
    Superseded,
}

pub(super) async fn start(
    client: &ReqwestBoatControlApi,
    id: &str,
    request: BoatStopRequest,
) -> Result<BoatStopResponse> {
    let response = client
        .transport
        .send(BoatHttpRequest {
            method: BoatHttpMethod::Post,
            route: BoatRoute::SandboxStop(id.to_owned()),
            body: Some(payload::encode(&request)?),
            idempotency_key: None,
        })
        .await?;
    if !matches!(response.status, 200 | 202) {
        return Err(acknowledgment::mutation_status(response.status));
    }
    let envelope: StopEnvelope = payload::decode_mutation(&response.body)?;
    let stopped = envelope.result;
    if !envelope.ok
        || envelope.kind != "sandbox.stopping"
        || envelope.id != id
        || !matches!(
            (response.status, stopped.status),
            (202, BoatStopResponseStatus::Archiving) | (200, BoatStopResponseStatus::Archived)
        )
        || stopped
            .sandbox
            .as_ref()
            .is_some_and(|sandbox| sandbox.id != id)
        || stopped
            .operation
            .as_ref()
            .is_some_and(|operation| !operation.id.as_deref().is_some_and(valid_stop_id))
    {
        return Err(Error::DeliveryAmbiguous);
    }
    Ok(stopped)
}

pub(super) async fn get(
    client: &ReqwestBoatControlApi,
    id: &str,
    stop_id: &str,
) -> Result<BoatStopOperation> {
    let response = client
        .transport
        .send(BoatHttpRequest {
            method: BoatHttpMethod::Get,
            route: BoatRoute::SandboxStopStatus {
                sandbox_id: id.to_owned(),
                stop_id: stop_id.to_owned(),
            },
            body: None,
            idempotency_key: None,
        })
        .await?;
    if response.status != 200 {
        return Err(acknowledgment::read_status(response.status));
    }
    let envelope: StopStatusEnvelope = payload::decode(&response.body)?;
    if !envelope.ok
        || envelope.kind != "stop.status"
        || envelope.id != id
        || envelope.stop.id.as_deref() != Some(stop_id)
    {
        return Err(Error::InvalidResponse);
    }
    Ok(envelope.stop)
}

#[derive(Deserialize)]
struct StopEnvelope {
    ok: bool,
    #[serde(rename = "type")]
    kind: String,
    id: String,
    #[serde(flatten)]
    result: BoatStopResponse,
}

#[derive(Deserialize)]
struct StopStatusEnvelope {
    ok: bool,
    #[serde(rename = "type")]
    kind: String,
    id: String,
    stop: BoatStopOperation,
}
