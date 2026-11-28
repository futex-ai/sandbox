//! Protected Boat port registration.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    transport::request::{BoatHttpMethod, BoatHttpRequest, BoatRoute},
};

use super::{acknowledgment, client::ReqwestBoatControlApi, payload};

/// Options for a Boat port registration.
#[derive(Clone, Serialize)]
pub struct BoatHostPortRequest {
    /// TCP port inside the sandbox.
    pub port: u16,
    /// Must be false to require a credential at the ingress.
    pub public: bool,
    /// Relay to a workload that listens only on loopback.
    pub localhost: bool,
    /// Optional display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Boat's acknowledgment of a port registration.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatHostPortResponse {
    /// Provider URL. The full value can carry a secret.
    pub url: String,
    /// Registered TCP port.
    pub port: u16,
    /// Whether the provider requires a credential.
    pub is_protected: bool,
    /// Provider access mode.
    pub access: BoatHostPortAccess,
}

impl BoatHostPortResponse {
    /// Checks the non-URL proof of a private registration for the requested port.
    pub(crate) fn confirms_private_port(&self, port: u16) -> bool {
        self.port == port && self.is_protected && self.access == BoatHostPortAccess::Private
    }
}

impl fmt::Debug for BoatHostPortResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoatHostPortResponse")
            .field("url", &"[redacted]")
            .field("port", &self.port)
            .field("is_protected", &self.is_protected)
            .field("access", &self.access)
            .finish()
    }
}

/// Provider access mode of the registered port.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatHostPortAccess {
    /// A credential protects the port.
    Private,
    /// The port accepts unauthenticated traffic.
    Public,
}

pub(super) async fn register(
    client: &ReqwestBoatControlApi,
    id: &str,
    request: BoatHostPortRequest,
) -> Result<BoatHostPortResponse> {
    if request.port == 0 || request.public {
        return Err(Error::InvalidRequest);
    }
    let response = client
        .transport
        .send(BoatHttpRequest {
            method: BoatHttpMethod::Post,
            route: BoatRoute::SandboxHost(id.to_owned()),
            body: Some(payload::encode(&request)?),
            idempotency_key: None,
        })
        .await?;
    match response.status {
        200 => {}
        400 => return Err(Error::HostPortRefused),
        status => return Err(acknowledgment::mutation_status(status)),
    }
    let envelope: HostPortEnvelope = payload::decode_mutation(&response.body)?;
    if !envelope.ok
        || envelope.kind != "port.hosted"
        || !envelope.port.confirms_private_port(request.port)
    {
        return Err(Error::DeliveryAmbiguous);
    }
    Ok(envelope.port)
}

#[derive(Deserialize)]
struct HostPortEnvelope {
    ok: bool,
    #[serde(rename = "type")]
    kind: String,
    #[serde(flatten)]
    port: BoatHostPortResponse,
}
