//! Runs terminal integration cases with the production constructor and local TLS roots.

use std::{env, path::Path, process::Command, time::Duration};

use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    OperationId, ProviderRef, TerminalId,
};

use super::{
    fixture::Fixture,
    state::CAPTURE_SOURCE,
    terminal_routes::{BOOT, PID, START},
    tls,
};

pub(crate) use super::runtime_routes::finished;

const CERTIFICATE_DIRECTORY: &str = "SANDBOX_BOAT_TERMINAL_TEST_CERTIFICATE_DIRECTORY";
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

pub(crate) async fn run<F, T>(case: &str, test: F)
where
    F: FnOnce(Fixture) -> T,
    T: Future<Output = ()>,
{
    if let Some(directory) = env::var_os(CERTIFICATE_DIRECTORY) {
        let conventions = BoatRuntimeConventions::default()
            .with_terminal_tag_prefix(PREFIX)
            .unwrap();
        let fixture = Fixture::start_with_native_roots(Path::new(&directory), conventions).await;
        tokio::time::timeout(Duration::from_secs(60), test(fixture))
            .await
            .unwrap();
        return;
    }

    let directory = tempfile::tempdir().unwrap();
    tls::write_identity(directory.path());
    let (_, name) = case.split_once("::").unwrap();
    let output = Command::new("/usr/bin/timeout")
        .args(["--kill-after=2s", "30s"])
        .arg(env::current_exe().unwrap())
        .args(["--exact", name])
        .env(CERTIFICATE_DIRECTORY, directory.path())
        .env("SSL_CERT_FILE", directory.path().join("certificate.pem"))
        .env_remove("SSL_CERT_DIR")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

macro_rules! terminal_test {
    ($name:ident, $fixture:ident, $body:block) => {
        #[tokio::test]
        async fn $name() {
            super::support::terminal_fixture::run(
                concat!(module_path!(), "::", stringify!($name)),
                |$fixture| async move $body,
            ).await;
        }
    };
}

pub(crate) use terminal_test;
