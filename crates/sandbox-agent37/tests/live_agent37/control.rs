//! Bounded control-plane reads and cleanup for the live test's own templates.

use std::{io, time::Duration};

use reqwest::{
    Client, Method, Response, StatusCode,
    header::{AUTHORIZATION, HeaderValue},
    redirect::Policy,
};
use serde::Deserialize;
use serde_json::Value;
use url::Url;

use super::support::{LiveResult, LiveStage};

const LIST_LIMIT: usize = 16 * 1024 * 1024;
const TEMPLATE_LIMIT: usize = 1024 * 1024;

/// An origin-pinned client that never sends the workspace key to an embed host.
pub(super) struct LiveControl {
    client: Client,
    origin: Url,
    authorization: HeaderValue,
}

#[derive(Deserialize)]
struct Inventory {
    data: Vec<Value>,
}

impl LiveControl {
    /// Uses the adapter's exact control origin and rejects all redirects.
    pub(super) fn new(origin: Url, key: &str) -> LiveResult<Self> {
        let client = Client::builder()
            .tls_backend_rustls()
            .https_only(true)
            .no_proxy()
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .stage("build live control client")?;
        let mut authorization =
            HeaderValue::from_str(&format!("Bearer {key}")).stage("encode workspace key")?;
        authorization.set_sensitive(true);
        Ok(Self {
            client,
            origin,
            authorization,
        })
    }

    /// Reads one unfiltered instance inventory response.
    pub(super) async fn instances(&self) -> LiveResult<Vec<Value>> {
        self.inventory("instances").await.stage("list instances")
    }

    /// Reads one workspace template inventory response.
    pub(super) async fn templates(&self) -> LiveResult<Vec<Value>> {
        self.inventory("templates").await.stage("list templates")
    }

    /// Reads a template by its bare name. A 404 means the name is absent.
    pub(super) async fn template(&self, name: &str) -> LiveResult<Option<Value>> {
        let response = self
            .request(Method::GET, &["templates", name])
            .await
            .stage("read live template")?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        expect_status(&response, StatusCode::OK).stage("read live template")?;
        let body = read_body(response, TEMPLATE_LIMIT).await?;
        let template = serde_json::from_slice(&body)
            .map_err(|_| io::Error::other("invalid live template response"))?;
        Ok(Some(template))
    }

    /// Deletes a name already identified as part of this test's namespace.
    pub(super) async fn delete_template(&self, name: &str) -> LiveResult<()> {
        let response = self
            .request(Method::DELETE, &["templates", name])
            .await
            .stage("delete live template")?;
        match response.status() {
            StatusCode::OK | StatusCode::NOT_FOUND => Ok(()),
            status => Err(io::Error::other(format!(
                "delete live template returned HTTP {}",
                status.as_u16()
            ))),
        }
    }

    async fn inventory(&self, collection: &str) -> LiveResult<Vec<Value>> {
        let response = self.request(Method::GET, &[collection]).await?;
        expect_status(&response, StatusCode::OK)?;
        let body = read_body(response, LIST_LIMIT).await?;
        let inventory: Inventory = serde_json::from_slice(&body)
            .map_err(|_| io::Error::other("invalid inventory response"))?;
        Ok(inventory.data)
    }

    async fn request(&self, method: Method, segments: &[&str]) -> LiveResult<Response> {
        let mut url = self.origin.clone();
        url.path_segments_mut()
            .map_err(|_| io::Error::other("invalid live control origin"))?
            .pop_if_empty()
            .push("v1")
            .extend(segments);
        self.client
            .request(method, url)
            .header(AUTHORIZATION, self.authorization.clone())
            .send()
            .await
            .map_err(reqwest::Error::without_url)
            .stage("send control request")
    }
}

fn expect_status(response: &Response, expected: StatusCode) -> LiveResult<()> {
    if response.status() != expected {
        return Err(io::Error::other(format!(
            "expected HTTP {}, got HTTP {}",
            expected.as_u16(),
            response.status().as_u16()
        )));
    }
    Ok(())
}

async fn read_body(mut response: Response, limit: usize) -> LiveResult<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)
        .stage("read control response")?
    {
        if chunk.len() > limit - body.len() {
            return Err(io::Error::other("control response exceeded its size limit"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
