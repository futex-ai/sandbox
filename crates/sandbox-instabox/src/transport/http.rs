//! Production HTTPS client with a fixed origin, no redirects, and bounded bodies.

use std::{fmt, time::Duration};

use async_trait::async_trait;
use reqwest::{Certificate, Client, ClientBuilder, Method, header};

use crate::{
    config::InstaboxAdapterConfig,
    error::{Error, Result},
};

use super::{
    request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
    settings::InstaboxHttpSettings,
};

/// HTTP response data needed by typed control decoders.
#[derive(Clone)]
pub struct InstaboxHttpResponse {
    /// Provider HTTP status.
    pub status: u16,
    /// Exact response bytes within the configured bound.
    pub body: Vec<u8>,
    /// Retry timing header, if supplied as text.
    pub retry_after: Option<String>,
}

impl fmt::Debug for InstaboxHttpResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InstaboxHttpResponse")
            .field("status", &self.status)
            .field("body_bytes", &self.body.len())
            .finish_non_exhaustive()
    }
}

/// Injectable transport used by InstaBox control operations.
#[unimock::unimock(api = InstaboxHttpTransportMock)]
#[async_trait]
pub trait InstaboxHttpTransport: Send + Sync {
    /// Validates and sends a single request to the configured origin.
    ///
    /// `InvalidRequest` proves that dispatch did not occur. The transport
    /// derives `X-Confirm-Delete` from the exact request's DELETE target.
    async fn send(&self, request: InstaboxHttpRequest) -> Result<InstaboxHttpResponse>;
}

/// Bounded reqwest transport with account credentials outside the workload.
pub struct ReqwestInstaboxHttpTransport {
    client: Client,
    pub(super) runtime_client: Client,
    pub(super) origin: String,
    pub(super) api_key: header::HeaderValue,
    settings: InstaboxHttpSettings,
}

impl ReqwestInstaboxHttpTransport {
    /// Constructs a client with the default TLS trust and budgets.
    pub fn new(config: InstaboxAdapterConfig) -> Result<Self> {
        Self::with_settings(config, InstaboxHttpSettings::default(), None)
    }

    /// Constructs a strict HTTPS client with optional additional PEM roots.
    ///
    /// Certificate and host verification stay active with extra roots.
    pub fn with_settings(
        config: InstaboxAdapterConfig,
        settings: InstaboxHttpSettings,
        extra_root_pem: Option<&[u8]>,
    ) -> Result<Self> {
        settings.validate()?;
        let Ok(mut api_key) = header::HeaderValue::from_str(config.api_key()) else {
            return Err(Error::InvalidRequest);
        };
        api_key.set_sensitive(true);
        let certificates = if let Some(pem) = extra_root_pem {
            match Certificate::from_pem_bundle(pem) {
                Ok(certificates) if !certificates.is_empty() => certificates,
                _ => return Err(Error::InvalidRequest),
            }
        } else {
            Vec::new()
        };
        let client = build_client(
            https_builder(settings.connect_timeout, &certificates)
                .read_timeout(settings.read_timeout)
                .timeout(settings.request_timeout),
        )?;
        let runtime_client = build_client(https_builder(settings.connect_timeout, &certificates))?;
        Ok(Self {
            client,
            runtime_client,
            origin: config.api_origin().to_owned(),
            api_key,
            settings,
        })
    }
}

fn https_builder(connect_timeout: Duration, roots: &[Certificate]) -> ClientBuilder {
    roots.iter().cloned().fold(
        Client::builder()
            .https_only(true)
            .connect_timeout(connect_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never()),
        ClientBuilder::add_root_certificate,
    )
}

fn build_client(builder: ClientBuilder) -> Result<Client> {
    match builder.build() {
        Ok(client) => Ok(client),
        Err(source) => Err(Error::internal_with(source, "build InstaBox HTTPS client")),
    }
}

#[async_trait]
impl InstaboxHttpTransport for ReqwestInstaboxHttpTransport {
    async fn send(&self, request: InstaboxHttpRequest) -> Result<InstaboxHttpResponse> {
        let path = request.validated_path()?;
        let url = format!("{}/v1{path}", self.origin);
        let method = match request.method {
            InstaboxHttpMethod::Get => Method::GET,
            InstaboxHttpMethod::Post => Method::POST,
            InstaboxHttpMethod::Delete => Method::DELETE,
        };
        let mut builder = self
            .client
            .request(method, url)
            .header("X-API-Key", self.api_key.clone())
            .header(
                header::USER_AGENT,
                concat!("sandbox-instabox/", env!("CARGO_PKG_VERSION")),
            );
        if let Some(id) = request.delete_confirmation() {
            builder = builder.header("X-Confirm-Delete", id);
        }
        if let Some(key) = request.idempotency_key {
            builder = builder.header("Idempotency-Key", key);
        }
        if let Some(body) = request.body {
            builder = builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(body);
        }

        let ambiguous = request.method == InstaboxHttpMethod::Post;
        let response = match builder.send().await {
            Ok(response) => response,
            Err(_) => return Err(delivery_error(ambiguous)),
        };
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let limit = match (request.method, request.route) {
            (InstaboxHttpMethod::Get, InstaboxRoute::Snapshots) => {
                self.settings.max_snapshot_list_response_bytes
            }
            _ => self.settings.max_response_bytes,
        };
        let body = bounded_body(response, limit, ambiguous).await?;
        Ok(InstaboxHttpResponse {
            status,
            body,
            retry_after,
        })
    }
}

async fn bounded_body(
    mut response: reqwest::Response,
    limit: usize,
    ambiguous: bool,
) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(limit_error(ambiguous));
    }
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if chunk.len() <= limit.saturating_sub(body.len()) => {
                body.extend_from_slice(&chunk);
            }
            Ok(Some(_)) => return Err(limit_error(ambiguous)),
            Ok(None) => return Ok(body),
            Err(_) => return Err(delivery_error(ambiguous)),
        }
    }
}

fn delivery_error(ambiguous: bool) -> Error {
    if ambiguous {
        Error::DeliveryAmbiguous
    } else {
        Error::Unavailable
    }
}

fn limit_error(ambiguous: bool) -> Error {
    if ambiguous {
        Error::DeliveryAmbiguous
    } else {
        Error::ResponseTooLarge
    }
}
