//! Boat resume and auto-stop timeout mutations.

use serde::Deserialize;

use crate::{
    error::{Error, Result},
    runtime_conventions::valid_ttl_seconds,
    transport::request::{BoatHttpMethod, BoatHttpRequest, BoatRoute},
};

use super::{
    acknowledgment,
    client::ReqwestBoatControlApi,
    payload::{self, SandboxEnvelope},
    refusal,
    types::{
        BoatResumeRequest, BoatResumeResponse, BoatResumeStatus, BoatSandbox,
        BoatUpdateSandboxRequest,
    },
};

pub(super) async fn resume(
    client: &ReqwestBoatControlApi,
    id: &str,
    request: BoatResumeRequest,
) -> Result<BoatResumeResponse> {
    if !request.no_env || !valid_ttl_seconds(request.ttl_seconds) {
        return Err(Error::InvalidRequest);
    }
    let response = client
        .transport
        .send(BoatHttpRequest {
            method: BoatHttpMethod::Post,
            route: BoatRoute::SandboxResume(id.to_owned()),
            body: Some(payload::encode(&request)?),
            idempotency_key: None,
        })
        .await?;
    if !matches!(response.status, 200 | 202) {
        if let Some(status) = refusal::resume_conflict(&response) {
            return Ok(BoatResumeResponse {
                status,
                sandbox: None,
            });
        }
        if let Some(refusal) = refusal::start_refusal(&response) {
            return Err(Error::StartRefused { refusal });
        }
        return Err(acknowledgment::mutation_status(response.status));
    }
    let envelope: ResumeEnvelope = payload::decode_mutation(&response.body)?;
    let resumed = envelope.result;
    if !envelope.ok
        || envelope.kind != "sandbox.resuming"
        || envelope.id != id
        || !matches!(
            (response.status, resumed.status),
            (200, BoatResumeStatus::Running) | (202, BoatResumeStatus::Resuming)
        )
        || resumed
            .sandbox
            .as_ref()
            .is_some_and(|sandbox| sandbox.id != id)
    {
        return Err(Error::DeliveryAmbiguous);
    }
    Ok(resumed)
}

pub(super) async fn update(
    client: &ReqwestBoatControlApi,
    id: &str,
    request: BoatUpdateSandboxRequest,
) -> Result<BoatSandbox> {
    if !valid_ttl_seconds(request.ttl_seconds) {
        return Err(Error::InvalidRequest);
    }
    let response = client
        .transport
        .send(BoatHttpRequest {
            method: BoatHttpMethod::Patch,
            route: BoatRoute::Sandbox(id.to_owned()),
            body: Some(payload::encode(&request)?),
            idempotency_key: None,
        })
        .await?;
    if response.status != 200 {
        return Err(acknowledgment::mutation_status(response.status));
    }
    let envelope: SandboxEnvelope = payload::decode_mutation(&response.body)?;
    if !envelope.ok
        || envelope.kind != "sandbox.updated"
        || envelope.sandbox.id != id
        || envelope.sandbox.ttl_seconds != Some(request.ttl_seconds)
    {
        return Err(Error::DeliveryAmbiguous);
    }
    Ok(envelope.sandbox)
}

#[derive(Deserialize)]
struct ResumeEnvelope {
    ok: bool,
    #[serde(rename = "type")]
    kind: String,
    id: String,
    #[serde(flatten)]
    result: BoatResumeResponse,
}
