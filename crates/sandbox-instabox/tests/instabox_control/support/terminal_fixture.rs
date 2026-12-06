//! Requests and a TLS fixture with a custom supervisor discovery prefix.

use std::{sync::Arc, time::Duration};

use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    control::client::ReqwestInstaboxControlApi,
};
use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    OperationId, ProviderRef, TerminalId,
};

use super::{
    clock::fixture_clock,
    fixture::{Fixture, profile},
    state::MACHINE_ID,
    terminal_routes::{BOOT, PID, START},
    wire::CapturedRequest,
};

pub(crate) const PREFIX: &str = "fixture.terminal_v1-";

pub(crate) struct TerminalFixture {
    pub(crate) api: Fixture,
    pub(crate) backend: InstaboxSandboxBackend,
}

impl TerminalFixture {
    pub(crate) async fn start() -> Self {
        let api = Fixture::start().await;
        let conventions = InstaboxRuntimeConventions::new("fixture-template")
            .unwrap()
            .with_terminal_tag_prefix(PREFIX)
            .unwrap();
        let config = InstaboxAdapterConfig::new(
            "fixture-backend",
            "fixture-key",
            [("general".to_owned(), profile())].into(),
            conventions,
        )
        .unwrap()
        .with_api_origin(&api.origin)
        .unwrap();
        let transport = Arc::new(api.transport(Default::default()));
        let control = Arc::new(ReqwestInstaboxControlApi::with_transport(transport.clone()));
        let backend = InstaboxSandboxBackend::with_runtime_transport(config, control, transport)
            .with_clock(fixture_clock());
        Self { api, backend }
    }
}

pub(crate) fn sandbox() -> ProviderRef {
    ProviderRef::new(MACHINE_ID)
}

pub(crate) fn create_request() -> BackendTerminalCreateRequest {
    BackendTerminalCreateRequest {
        terminal_id: TerminalId::new(),
        operation_id: OperationId::new(),
        sandbox_provider_ref: sandbox(),
        cwd: None,
        provider_log_limit: 8192,
    }
}

pub(crate) fn expected_ref(id: TerminalId) -> ProviderRef {
    ProviderRef::new(format!("instabox-pty-v1:{id}:{PID}:{START}:{BOOT}"))
}

pub(crate) fn input_request(terminal: &BackendTerminal, bytes: &[u8]) -> BackendInputRequest {
    BackendInputRequest {
        sandbox_provider_ref: sandbox(),
        terminal_provider_ref: terminal.provider_ref.clone(),
        input: bytes.to_vec(),
    }
}

pub(crate) fn output_request(terminal: &BackendTerminal) -> BackendOutputRequest {
    BackendOutputRequest {
        sandbox_provider_ref: sandbox(),
        terminal_provider_ref: terminal.provider_ref.clone(),
        provider_log_path: terminal.provider_log_path.clone(),
        offset: 0,
        max_bytes: 4096,
        provider_log_limit: 8192,
        wait: Duration::ZERO,
    }
}

pub(crate) fn command(row: &CapturedRequest) -> &str {
    row.body["cmd"].as_str().unwrap_or_default()
}

pub(crate) fn gate_count(captured: &[CapturedRequest]) -> usize {
    captured
        .iter()
        .filter(|row| row.method == "GET" && row.path == format!("/v1/machines/{MACHINE_ID}"))
        .count()
}

/// Finds file downloads and their positions in the captured request sequence.
pub(crate) fn download_requests(
    captured: &[CapturedRequest],
) -> impl Iterator<Item = (usize, &CapturedRequest)> {
    captured
        .iter()
        .enumerate()
        .filter(|(_, row)| row.method == "GET" && row.path.contains("/files/content?"))
}

pub(crate) fn terminal_inputs(captured: &[CapturedRequest]) -> Vec<&CapturedRequest> {
    captured
        .iter()
        .filter(|row| command(row).contains(" terminal-input "))
        .collect()
}
