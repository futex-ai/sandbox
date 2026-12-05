//! HTTP status and protocol metadata from the production no-redirect clients.

use async_trait::async_trait;
use sandbox_boat::{
    error::Result,
    transport::{
        http::{BoatHttpResponse, BoatHttpTransport, ReqwestBoatHttpTransport},
        request::{BoatHttpRequest, BoatRoute},
        runtime::{BoatByteStream, BoatRuntimeRequest, BoatRuntimeTransport},
        runtime_route::RuntimeRoute,
    },
};
use serde::Deserialize;

/// Delegates every call unchanged and writes only protocol metadata to test output.
pub(super) struct LiveTransport(pub(super) ReqwestBoatHttpTransport);

#[async_trait]
impl BoatHttpTransport for LiveTransport {
    async fn send(&self, request: BoatHttpRequest) -> Result<BoatHttpResponse> {
        let method = request.method;
        let path = control_path(&request.route);
        let result = self.0.send(request).await;
        match &result {
            Ok(response) => report(
                &format!("{method:?} {path}"),
                response.status,
                &response.body,
            ),
            Err(error) => eprintln!("{method:?} {path}: no HTTP status available ({error})"),
        }
        result
    }
}

#[async_trait]
impl BoatRuntimeTransport for LiveTransport {
    async fn request(&self, request: BoatRuntimeRequest) -> Result<Vec<u8>> {
        let operation = runtime_operation(&request.route);
        let result = self.0.request(request).await;
        match &result {
            Ok(body) => report(operation, 200, body),
            Err(error) => eprintln!("{operation}: provider status and code unavailable ({error})"),
        }
        result
    }

    async fn attach(&self, request: BoatRuntimeRequest) -> Result<BoatByteStream> {
        let operation = runtime_operation(&request.route);
        let result = self.0.attach(request).await;
        match &result {
            Ok(_) => eprintln!("{operation}: HTTP 200"),
            Err(error) => eprintln!("{operation}: provider status and code unavailable ({error})"),
        }
        result
    }
}

fn control_path(route: &BoatRoute) -> &'static str {
    match route {
        BoatRoute::Sandboxes { .. } => "/sandboxes",
        BoatRoute::Sandbox(_) => "/sandboxes/{id}",
        BoatRoute::SandboxHost(_) => "/sandboxes/{id}/host",
        BoatRoute::SandboxStop(_) => "/sandboxes/{id}/stop",
        BoatRoute::SandboxStopStatus { .. } => "/sandboxes/{id}/stops/{stop_id}",
        BoatRoute::SandboxResume(_) => "/sandboxes/{id}/resume",
        BoatRoute::SandboxNetwork(_) => "/sandboxes/{id}/network",
        BoatRoute::SavedSnapshots | BoatRoute::SavedSnapshotList(_) => "/saved-snapshots",
        BoatRoute::SavedSnapshot(_) => "/saved-snapshots/{name}",
        BoatRoute::Limits => "/limits",
    }
}

fn runtime_operation(route: &RuntimeRoute) -> &'static str {
    match route {
        RuntimeRoute::Commands(_) => "POST /sandboxes/{id}/commands",
        RuntimeRoute::Stop { .. } => "DELETE /sandboxes/{id}/commands/{process}",
        RuntimeRoute::Attach { .. } => "GET /sandboxes/{id}/commands/{process}/stream",
        RuntimeRoute::Upload { .. } => "PUT /sandboxes/{id}/files",
        RuntimeRoute::Download { .. } => "GET /sandboxes/{id}/files",
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    #[serde(rename = "type")]
    kind: Option<String>,
    code: Option<String>,
    error: Option<ErrorMetadata>,
    exit_code: Option<i32>,
}

#[derive(Deserialize)]
struct ErrorMetadata {
    code: Option<String>,
}

fn report(operation: &str, status: u16, body: &[u8]) {
    let metadata = serde_json::from_slice::<Metadata>(body).unwrap_or_default();
    let kind = metadata
        .kind
        .as_deref()
        .filter(|tag| safe_tag(tag))
        .unwrap_or("none");
    let code = metadata
        .code
        .or_else(|| metadata.error.and_then(|error| error.code));
    let code = code
        .as_deref()
        .filter(|tag| safe_tag(tag))
        .unwrap_or("none");
    if let Some(exit) = metadata.exit_code {
        eprintln!("{operation}: HTTP {status}, type {kind}, code {code}, exit {exit}");
    } else {
        eprintln!("{operation}: HTTP {status}, type {kind}, code {code}");
    }
}

fn safe_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 64
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || b"._".contains(&byte))
}
