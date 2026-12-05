//! Private port publication and inventory on the fixed control origin.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    transport::request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
};

use super::{client::ReqwestInstaboxControlApi, payload};

/// Availability and published ports for one machine.
#[derive(Deserialize)]
pub struct PortList {
    /// Whether the provider serves port traffic.
    pub enabled: bool,
    /// Publications the provider reports for the machine.
    pub ports: Vec<PortPublication>,
}

impl fmt::Debug for PortList {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PortList")
            .field("enabled", &self.enabled)
            .field("port_count", &self.ports.len())
            .finish()
    }
}

/// One publication. Its token is present only after creation or rotation.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortPublication {
    /// Identity of this publication and token generation.
    pub id: String,
    /// Exact provider machine ID.
    pub machine_id: String,
    /// Port inside the machine.
    pub port: u16,
    /// Provider URL used to confirm the configured upstream.
    pub url: String,
    /// Whether the proxy requires a credential.
    pub access: PortAccess,
    /// Published protocol. An omitted value means HTTP.
    pub protocol: Option<PortProtocol>,
    /// Private port credential from a publication or rotation response.
    pub token: Option<String>,
}

impl fmt::Debug for PortPublication {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PortPublication")
            .field("port", &self.port)
            .field("access", &self.access)
            .field("protocol", &self.protocol)
            .field("has_token", &self.token.is_some())
            .finish()
    }
}

/// Credential policy for a published port.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PortAccess {
    /// Traffic needs no credential.
    Public,
    /// Traffic needs the publication's token.
    Private,
}

/// Protocol exposed by the proxy.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PortProtocol {
    /// HTTP over HTTPS.
    Http,
    /// Raw TCP over TLS.
    Tcp,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PublishBody {
    port: u16,
    access: PortAccess,
    #[serde(skip_serializing_if = "Option::is_none")]
    rotate_token: Option<bool>,
}

/// Checks the publication identifier before it can name a token record.
pub(crate) fn valid_publication_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Checks the private port prefix, size, and cookie value grammar.
pub(crate) fn valid_token(token: &str) -> bool {
    (5..=512).contains(&token.len())
        && token.starts_with("ibp_")
        && token
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b',' | b';' | b'\\'))
}

pub(super) async fn list(client: &ReqwestInstaboxControlApi, id: &str) -> Result<PortList> {
    let list: PortList = client
        .read(InstaboxRoute::MachinePorts(id.to_owned()))
        .await?;
    if list.ports.iter().any(|port| port.machine_id != id) {
        return Err(Error::InvalidResponse);
    }
    Ok(list)
}

pub(super) async fn publish(
    client: &ReqwestInstaboxControlApi,
    id: &str,
    port: u16,
    rotate_token: bool,
) -> Result<PortPublication> {
    let body = PublishBody {
        port,
        access: PortAccess::Private,
        rotate_token: rotate_token.then_some(true),
    };
    let Ok(body) = serde_json::to_vec(&body) else {
        return Err(Error::InvalidRequest);
    };
    let response = client
        .transport
        .send(InstaboxHttpRequest {
            method: InstaboxHttpMethod::Post,
            route: InstaboxRoute::MachinePorts(id.to_owned()),
            body: Some(body),
            idempotency_key: None,
        })
        .await?;
    match response.status {
        200 | 201 => payload::decode(&response.body),
        400 => Err(Error::PortRefused),
        401 | 403 => Err(Error::Unauthorized),
        404 => Err(Error::NotFound),
        _ => Err(Error::Unavailable),
    }
}
