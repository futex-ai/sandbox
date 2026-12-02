//! Embed link minting on the Agent37 control plane.

use std::{iter::once, ops::RangeInclusive};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    runtime::CheckedPort,
    transport::{HttpsClient, InstanceId, Plane, Route},
};

use super::{client::decode, refusal};

const TOKEN_LENGTH: usize = 40;

#[derive(Serialize)]
struct Request {
    port: u16,
    ttl_seconds: u64,
    embed: bool,
}

/// The provider's embed link and confirmation fields.
#[derive(Deserialize)]
pub(crate) struct SignedUrl {
    url: String,
    #[serde(default)]
    domain_urls: Vec<String>,
    port: u16,
    expires_at: i128,
}

impl SignedUrl {
    /// Confirms the port and expiration before returning the exact upstream.
    pub(crate) fn confirm(
        &self,
        id: &InstanceId,
        port: u16,
        routing_domain: &str,
        expiration_window: RangeInclusive<i128>,
    ) -> Option<String> {
        if self.port != port || !expiration_window.contains(&self.expires_at) {
            return None;
        }
        let prefix = format!("https://{}-{port}-", id.as_str());
        let suffix = format!(".{routing_domain}/");
        let mut matched_token = None;
        for url in once(&self.url).chain(&self.domain_urls) {
            let Some(token) = url
                .strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(&suffix))
            else {
                continue;
            };
            if token.len() != TOKEN_LENGTH
                || !token
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                continue;
            }
            if matched_token.is_some_and(|previous| previous != token) {
                return None;
            }
            matched_token = Some(token);
        }
        matched_token.map(|token| format!("{prefix}{token}{suffix}"))
    }
}

/// Sends one embed link request and decodes the confirmation.
pub(super) async fn mint(
    http: &HttpsClient,
    id: &InstanceId,
    port: CheckedPort,
    ttl_seconds: u64,
) -> Result<SignedUrl> {
    let request = Request {
        port: port.get(),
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
