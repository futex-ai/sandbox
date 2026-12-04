//! Production transport calls with redacted protocol diagnostics.

use async_trait::async_trait;
use sandbox_instabox::{
    InstaboxAdapterError,
    transport::{
        http::{InstaboxHttpResponse, InstaboxHttpTransport, ReqwestInstaboxHttpTransport},
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
        runtime::{InstaboxByteStream, InstaboxRuntimeTransport, RuntimeRequest},
        runtime_files::{ChunkDownload, StagedUpload},
    },
};
use serde::Deserialize;

/// Delegates calls unchanged and reports only safe protocol metadata.
pub(super) struct LiveTransport(
    /// Production control and runtime transport.
    pub(super) ReqwestInstaboxHttpTransport,
);

#[async_trait]
impl InstaboxHttpTransport for LiveTransport {
    async fn send(
        &self,
        request: InstaboxHttpRequest,
    ) -> Result<InstaboxHttpResponse, InstaboxAdapterError> {
        let method = match request.method {
            InstaboxHttpMethod::Get => "GET",
            InstaboxHttpMethod::Post => "POST",
            InstaboxHttpMethod::Delete => "DELETE",
        };
        let route = route_template(&request.route);
        let result = self.0.send(request).await;
        match &result {
            Ok(response) => {
                let status = response.status;
                if let Some(code) = safe_error_code(&response.body) {
                    eprintln!("{method} {route}: HTTP {status}, code {code}");
                } else {
                    eprintln!("{method} {route}: HTTP {status}");
                }
            }
            Err(error) => eprintln!("{method} {route}: no HTTP status available ({error})"),
        }
        result
    }
}

#[async_trait]
impl InstaboxRuntimeTransport for LiveTransport {
    async fn exec(
        &self,
        request: RuntimeRequest,
        response_limit: usize,
    ) -> Result<Vec<u8>, InstaboxAdapterError> {
        report_runtime("exec", self.0.exec(request, response_limit).await)
    }

    async fn stream(
        &self,
        request: RuntimeRequest,
    ) -> Result<InstaboxByteStream, InstaboxAdapterError> {
        report_runtime("SSE exec", self.0.stream(request).await)
    }

    async fn upload(&self, request: StagedUpload) -> Result<(), InstaboxAdapterError> {
        report_runtime("staged upload", self.0.upload(request).await)
    }

    async fn download(&self, request: ChunkDownload) -> Result<Vec<u8>, InstaboxAdapterError> {
        report_runtime("chunk download", self.0.download(request).await)
    }
}

fn route_template(route: &InstaboxRoute) -> &'static str {
    match route {
        InstaboxRoute::ListMachines { .. } | InstaboxRoute::CreateMachine => "/v1/machines",
        InstaboxRoute::Machine(_) => "/v1/machines/{id}",
        InstaboxRoute::MachineLogs(_) => "/v1/machines/{id}/logs",
        InstaboxRoute::SuspendMachine(_) => "/v1/machines/{id}/suspend",
        InstaboxRoute::ResumeMachine(_) => "/v1/machines/{id}/resume",
        InstaboxRoute::MachineSnapshots(_) => "/v1/machines/{id}/snapshots",
        InstaboxRoute::MachinePorts(_) => "/v1/machines/{id}/ports",
        InstaboxRoute::Operation { .. } => "/v1/operations/{id}",
        InstaboxRoute::Snapshots => "/v1/snapshots",
        InstaboxRoute::Snapshot(_) => "/v1/snapshots/{id}",
        InstaboxRoute::Me => "/v1/me",
    }
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: ErrorMetadata,
}

#[derive(Deserialize)]
struct ErrorMetadata {
    code: String,
}

fn safe_error_code(body: &[u8]) -> Option<String> {
    let code = serde_json::from_slice::<ErrorEnvelope>(body)
        .ok()?
        .error
        .code;
    let is_safe = (1..=64).contains(&code.len())
        && code.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.')
        });
    is_safe.then_some(code)
}

fn report_runtime<T>(
    operation: &str,
    result: Result<T, InstaboxAdapterError>,
) -> Result<T, InstaboxAdapterError> {
    match &result {
        Ok(_) => eprintln!("{operation}: ok"),
        Err(error) => eprintln!("{operation}: {error}"),
    }
    result
}
