//! Bounded HTTPS exec and SSE transport with no replay.

use std::{
    fmt,
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};

use async_trait::async_trait;
use futures_core::Stream;
use futures_util::StreamExt;
use reqwest::{Method, RequestBuilder, header};
use serde::Serialize;

use crate::{
    control::payload::InstaboxProviderError,
    error::{Error, Result},
};

use super::{
    http::ReqwestInstaboxHttpTransport,
    runtime_files::{ChunkDownload, ChunkUpload},
    runtime_route::RuntimeRoute,
};

/// Maximum UTF-8 bytes of command text in one exec.
pub const MAX_COMMAND_BYTES: usize = 64 * 1024;
/// Maximum UTF-8 bytes sent on exec stdin.
pub const MAX_STDIN_BYTES: usize = 1024 * 1024;
/// Maximum provider execution time for one exec.
pub const MAX_EXEC_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_REQUEST_TIMEOUT: Duration = Duration::from_secs(610);
const MAX_REPLY_BYTES: usize = 1024 * 1024;
const ERROR_REPLY_BYTES: usize = 64 * 1024;
const SSE: &str = "text/event-stream";

/// An adapter-generated shell command and optional exact UTF-8 input.
pub struct ExecCommand {
    cmd: String,
    stdin: Option<String>,
}

impl ExecCommand {
    /// Validates provider command and stdin limits before dispatch.
    pub fn new(cmd: String, stdin: Option<String>) -> Result<Self> {
        if cmd.is_empty()
            || cmd.len() > MAX_COMMAND_BYTES
            || cmd.as_bytes().contains(&0)
            || stdin
                .as_ref()
                .is_some_and(|input| input.len() > MAX_STDIN_BYTES)
        {
            return Err(Error::InvalidRequest);
        }
        Ok(Self { cmd, stdin })
    }

    /// Returns the trusted command for explicit transport use.
    pub fn cmd(&self) -> &str {
        &self.cmd
    }

    /// Returns the exact stdin bytes as UTF-8 for explicit transport use.
    pub fn stdin(&self) -> Option<&str> {
        self.stdin.as_deref()
    }
}

impl fmt::Debug for ExecCommand {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExecCommand")
            .field("cmd_bytes", &self.cmd.len())
            .field("stdin_bytes", &self.stdin.as_ref().map(String::len))
            .finish()
    }
}

/// A runtime request with its own bounded timeout.
#[derive(Debug)]
pub struct RuntimeRequest {
    /// Exact runtime operation and machine.
    pub route: RuntimeRoute,
    /// The trusted command and input.
    pub command: ExecCommand,
    /// Whole HTTPS exchange budget, including the body.
    pub timeout: Duration,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExecBody<'a> {
    cmd: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    stdin: Option<&'a str>,
    timeout_seconds: u64,
    no_history: bool,
}

/// The exact bytes of an SSE reply. Diagnostics omit its contents.
pub struct InstaboxByteStream(Pin<Box<dyn Stream<Item = Result<Vec<u8>>> + Send>>);

impl InstaboxByteStream {
    /// Wraps the transport's byte stream without inspecting its contents.
    pub fn new(stream: Pin<Box<dyn Stream<Item = Result<Vec<u8>>> + Send>>) -> Self {
        Self(stream)
    }
}

impl Stream for InstaboxByteStream {
    type Item = Result<Vec<u8>>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.as_mut().poll_next(context)
    }
}

impl fmt::Debug for InstaboxByteStream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InstaboxByteStream")
            .finish_non_exhaustive()
    }
}

/// Injectable credentialed runtime transport over the configured HTTPS origin.
#[unimock::unimock(api = InstaboxRuntimeTransportMock)]
#[async_trait]
pub trait InstaboxRuntimeTransport: Send + Sync {
    /// Sends one exec and reads a complete JSON reply within the byte limit.
    async fn exec(&self, request: RuntimeRequest, response_limit: usize) -> Result<Vec<u8>>;
    /// Sends one exec and opens its SSE byte stream.
    async fn stream(&self, request: RuntimeRequest) -> Result<InstaboxByteStream>;
    /// Uploads one private staging chunk and verifies the acknowledgment.
    async fn upload(&self, request: ChunkUpload) -> Result<()>;
    /// Downloads one private staging chunk of exactly the declared size.
    async fn download(&self, request: ChunkDownload) -> Result<Vec<u8>>;
}

impl ReqwestInstaboxHttpTransport {
    pub(super) fn runtime_request(
        &self,
        method: Method,
        path: &str,
        timeout: Duration,
    ) -> Result<RequestBuilder> {
        if timeout.is_zero() || timeout > MAX_REQUEST_TIMEOUT {
            return Err(Error::InvalidRequest);
        }
        Ok(self
            .client
            .request(method, format!("{}{path}", self.origin))
            .timeout(timeout)
            .header("X-API-Key", self.api_key.clone())
            .header(
                header::USER_AGENT,
                concat!("sandbox-instabox/", env!("CARGO_PKG_VERSION")),
            ))
    }

    async fn runtime_response(
        &self,
        request: RuntimeRequest,
        sse: bool,
    ) -> Result<reqwest::Response> {
        let path = request.route.path()?;
        let builder = self.runtime_request(Method::POST, &path, request.timeout)?;
        let body = ExecBody {
            cmd: request.command.cmd(),
            stdin: request.command.stdin(),
            timeout_seconds: (request.timeout.as_secs()
                + u64::from(request.timeout.subsec_nanos() != 0))
            .clamp(1, MAX_EXEC_TIMEOUT.as_secs()),
            no_history: true,
        };
        let Ok(body) = serde_json::to_vec(&body) else {
            return Err(Error::InvalidRequest);
        };
        let mut builder = builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(body);
        if sse {
            builder = builder.header(header::ACCEPT, SSE);
        }
        let Ok(response) = builder.send().await else {
            return Err(Error::DeliveryAmbiguous);
        };
        if response.status() == 200 {
            Ok(response)
        } else {
            Err(runtime_error(response).await)
        }
    }
}

#[async_trait]
impl InstaboxRuntimeTransport for ReqwestInstaboxHttpTransport {
    async fn exec(&self, request: RuntimeRequest, response_limit: usize) -> Result<Vec<u8>> {
        if !(1..=MAX_REPLY_BYTES).contains(&response_limit) {
            return Err(Error::InvalidRequest);
        }
        let response = self.runtime_response(request, false).await?;
        bounded_body(response, response_limit).await
    }

    async fn stream(&self, request: RuntimeRequest) -> Result<InstaboxByteStream> {
        let response = self.runtime_response(request, true).await?;
        let is_sse = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|value| value.trim().eq_ignore_ascii_case(SSE));
        if !is_sse {
            return Err(Error::InvalidResponse);
        }
        let bytes = response.bytes_stream().map(|item| match item {
            Ok(bytes) => Ok(bytes.to_vec()),
            Err(_) => Err(Error::DeliveryAmbiguous),
        });
        Ok(InstaboxByteStream::new(Box::pin(bytes)))
    }

    async fn upload(&self, request: ChunkUpload) -> Result<()> {
        self.upload_chunk(request).await
    }

    async fn download(&self, request: ChunkDownload) -> Result<Vec<u8>> {
        self.download_chunk(request).await
    }
}

pub(super) async fn runtime_error(response: reqwest::Response) -> Error {
    match response.status().as_u16() {
        400 => Error::InvalidRequest,
        401 | 403 => Error::Unauthorized,
        404 => Error::NotFound,
        status @ (409 | 429) => {
            let error = bounded_body(response, ERROR_REPLY_BYTES)
                .await
                .ok()
                .and_then(|bytes| InstaboxProviderError::from_envelope(&bytes));
            match (status, error.as_ref().map(|error| error.code.as_str())) {
                (409, Some("machine_not_running")) | (429, Some("quota_exceeded")) => {
                    Error::Unavailable
                }
                _ => Error::DeliveryAmbiguous,
            }
        }
        _ => Error::DeliveryAmbiguous,
    }
}

pub(super) async fn bounded_body(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(Error::DeliveryAmbiguous);
    }
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if chunk.len() <= limit.saturating_sub(body.len()) => {
                body.extend_from_slice(&chunk);
            }
            Ok(None) => return Ok(body),
            Ok(Some(_)) | Err(_) => return Err(Error::DeliveryAmbiguous),
        }
    }
}
