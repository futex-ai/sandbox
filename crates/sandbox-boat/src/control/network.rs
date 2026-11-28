//! Read-only Boat network policy data.

use std::fmt;

use serde::Deserialize;

use crate::{
    error::{Error, Result},
    transport::request::{BoatHttpMethod, BoatHttpRequest, BoatRoute},
};

use super::{acknowledgment, client::ReqwestBoatControlApi, payload};

/// Effective policy of a Boat sandbox.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatNetworkPolicy {
    /// Outbound policy mode.
    pub mode: BoatNetworkMode,
    /// Provider's canonical outbound allow entries.
    pub allow: Vec<String>,
    /// Whether the host confirmed enforcement.
    pub status: BoatNetworkStatus,
    /// Direct inbound access mode, when supplied.
    pub inbound: Option<BoatNetworkInbound>,
    /// Source of the effective policy, when supplied.
    pub source: Option<BoatNetworkSource>,
    /// Whether the sandbox can use only its own credentials for the Boat API.
    pub api_bound: Option<bool>,
    /// Provider timestamp of the last update, if known.
    pub updated_at: Option<String>,
}

impl fmt::Debug for BoatNetworkPolicy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoatNetworkPolicy")
            .field("mode", &self.mode)
            .field("allow_count", &self.allow.len())
            .field("status", &self.status)
            .field("inbound", &self.inbound)
            .field("source", &self.source)
            .field("api_bound", &self.api_bound)
            .finish_non_exhaustive()
    }
}

/// Effective outbound network mode.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatNetworkMode {
    /// The sandbox can connect to any destination.
    Open,
    /// The sandbox cannot open an outbound connection.
    Deny,
    /// The sandbox can connect to destinations in the allowlist.
    Allow,
}

/// Provider confirmation of network enforcement.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatNetworkStatus {
    /// The host confirmed the policy.
    Enforced,
    /// The host has yet to confirm the policy.
    Pending,
    /// The provider reports an open policy.
    None,
}

/// Effective direct inbound network mode.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum BoatNetworkInbound {
    /// The sandbox accepts direct connections.
    Open,
    /// Boat and allowed addresses can connect directly.
    BoatOnly,
}

/// Source of the effective network policy.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BoatNetworkSource {
    /// Policy inherited from the sandbox environment.
    Environment,
    /// Policy set on the sandbox.
    Sandbox,
    /// Boat's default policy.
    Default,
}

pub(super) async fn get(client: &ReqwestBoatControlApi, id: &str) -> Result<BoatNetworkPolicy> {
    let response = client
        .transport
        .send(BoatHttpRequest {
            method: BoatHttpMethod::Get,
            route: BoatRoute::SandboxNetwork(id.to_owned()),
            body: None,
            idempotency_key: None,
        })
        .await?;
    if response.status != 200 {
        return Err(acknowledgment::read_status(response.status));
    }
    let envelope: NetworkEnvelope = payload::decode(&response.body)?;
    if !envelope.ok
        || envelope.kind != "network.info"
        || envelope
            .sandbox
            .and_then(|sandbox| sandbox.id)
            .is_some_and(|target| target != id)
    {
        return Err(Error::InvalidResponse);
    }
    Ok(envelope.network)
}

#[derive(Deserialize)]
struct NetworkEnvelope {
    ok: bool,
    #[serde(rename = "type")]
    kind: String,
    network: BoatNetworkPolicy,
    sandbox: Option<NetworkSandbox>,
}

#[derive(Deserialize)]
struct NetworkSandbox {
    id: Option<String>,
}
