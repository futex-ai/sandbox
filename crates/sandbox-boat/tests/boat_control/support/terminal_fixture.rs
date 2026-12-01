//! Runs terminal integration cases over local TLS with a custom tag prefix.

use std::time::Duration;

use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    OperationId, ProviderRef, TerminalId,
};

use super::{
    fixture::Fixture,
    state::CAPTURE_SOURCE,
    terminal_routes::{BOOT, PID, START},
};

pub(crate) use super::runtime_routes::finished;

pub const PREFIX: &str = "fixture.terminal_v1-";

pub fn sandbox() -> ProviderRef {
    ProviderRef::new(CAPTURE_SOURCE)
}

pub fn create_request() -> BackendTerminalCreateRequest {
    BackendTerminalCreateRequest {
        terminal_id: TerminalId::new(),
        operation_id: OperationId::new(),
        sandbox_provider_ref: sandbox(),
        cwd: None,
        provider_log_limit: 8192,
    }
}

pub fn expected_ref(id: TerminalId) -> ProviderRef {
    ProviderRef::new(format!("boat-pty-v1:{id}:{PID}:{START}:{BOOT}"))
}

pub fn input_request(terminal: &BackendTerminal, bytes: &[u8]) -> BackendInputRequest {
    BackendInputRequest {
        sandbox_provider_ref: sandbox(),
        terminal_provider_ref: terminal.provider_ref.clone(),
        input: bytes.to_vec(),
    }
}

pub fn output_request(terminal: &BackendTerminal) -> BackendOutputRequest {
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

pub(crate) async fn run<F, T>(test: F)
where
    F: FnOnce(Fixture) -> T,
    T: Future<Output = ()>,
{
    tokio::time::timeout(Duration::from_secs(30), async {
        let conventions = BoatRuntimeConventions::default()
            .with_terminal_tag_prefix(PREFIX)
            .unwrap();
        test(Fixture::start_with_conventions(conventions).await).await;
    })
    .await
    .unwrap();
}

macro_rules! terminal_test {
    ($name:ident, $fixture:ident, $body:block) => {
        #[tokio::test]
        async fn $name() {
            super::support::terminal_fixture::run(|$fixture| async move $body).await;
        }
    };
}

pub(crate) use terminal_test;
