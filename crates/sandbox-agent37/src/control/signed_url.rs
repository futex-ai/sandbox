//! Embed link minting on the Agent37 control plane.

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    transport::{HttpsClient, InstanceId, Plane, Route},
};

use super::{client::decode, refusal};

#[derive(Serialize)]
struct Request {
    port: u16,
    ttl_seconds: u64,
    embed: bool,
}

/// The provider's embed link and confirmation fields.
#[derive(Deserialize)]
pub(crate) struct SignedUrl {
    /// Untrusted URL text containing the credential.
    pub(crate) url: String,
    /// Port echoed by the provider.
    pub(crate) port: u16,
    /// Link expiration in Unix seconds.
    pub(crate) expires_at: i128,
}

/// Sends one embed link request and decodes the confirmation.
pub(super) async fn mint(
    http: &HttpsClient,
    id: &InstanceId,
    port: u16,
    ttl_seconds: u64,
) -> Result<SignedUrl> {
    let request = Request {
        port,
        ttl_seconds,
        embed: true,
    };
    let body = match serde_json::to_vec(&request) {
        Ok(body) => body,
        Err(_) => return Err(Error::InvalidRequest),
    };
    let response = http.send(Route::SignedUrl(id), Some(body)).await?;
    match response.status {
        StatusCode::OK | StatusCode::CREATED => decode(&response.body),
        _ => Err(refusal::read_failure(Plane::Control, &response)),
    }
}
