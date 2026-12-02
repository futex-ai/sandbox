//! Requests and controls for terminal cases on local TLS.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    OperationId, ProviderRef, SandboxTerminals, TerminalId, TerminalState,
};
use serde_json::json;

use super::{
    Action, CREATED, FakeServer, Fixture, INSTANCE_ID, Reply, TerminalAction, config,
    runtime_routes::shell_arguments,
    terminal_routes::{Terminal, key},
};

pub(crate) use super::terminal_routes::{BOOT, PID, SCHEMA, START, STORAGE};

pub(crate) const PREFIX: &str = "fixture.terminal_v1-";
pub(crate) const LOG_LIMIT: usize = 8192;

pub(crate) async fn start() -> Fixture {
    let conventions = Agent37RuntimeConventions::default()
        .with_terminal_tag_prefix(PREFIX)
        .unwrap();
    Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await
}

pub(crate) fn sandbox() -> ProviderRef {
    ProviderRef::new(INSTANCE_ID)
}

pub(crate) fn create_request() -> BackendTerminalCreateRequest {
    BackendTerminalCreateRequest {
        terminal_id: TerminalId::new(),
        operation_id: OperationId::new(),
        sandbox_provider_ref: sandbox(),
        cwd: None,
        provider_log_limit: LOG_LIMIT,
    }
}

pub(crate) fn expected_terminal(id: TerminalId) -> BackendTerminal {
    BackendTerminal {
        provider_ref: ProviderRef::new(format!("agent37-pty-v1:{id}:{PID}:{START}:{BOOT}")),
        provider_log_path: format!("{STORAGE}/{id}.log"),
        state: TerminalState::Ready,
    }
}

pub(crate) async fn create(fixture: &Fixture) -> (BackendTerminalCreateRequest, BackendTerminal) {
    assert_eq!(fixture.running().await, sandbox());
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    (request, terminal)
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
        provider_log_limit: LOG_LIMIT,
        wait: Duration::ZERO,
    }
}

pub(crate) fn update<T>(
    server: &FakeServer,
    id: TerminalId,
    change: impl FnOnce(&mut Terminal) -> T,
) -> T {
    server.terminals(|terminals| {
        change(
            terminals
                .records
                .get_mut(&key(INSTANCE_ID, &id.to_string()))
                .unwrap(),
        )
    })
}

pub(crate) fn actions(server: &FakeServer) -> Vec<TerminalAction> {
    server
        .runtime_actions()
        .into_iter()
        .filter_map(|action| match action {
            Action::Terminal(action) => Some(action),
            _ => None,
        })
        .collect()
}

pub(crate) fn result(code: i32, stdout: &str, stderr: &str) -> Reply {
    Reply::json(
        200,
        json!({
            "exit_code": code, "stdout": stdout, "stderr": stderr, "truncated": false
        }),
    )
}

pub(crate) fn python_commands(command: &str) -> impl Iterator<Item = (String, Vec<String>)> + '_ {
    command.split(" && ").map(|part| {
        let (_, body) = part
            .split_once("'import base64;exec(base64.b64decode(\"")
            .unwrap();
        let (source, suffix) = body.split_once("\"))'").unwrap();
        let source = String::from_utf8(STANDARD.decode(source).unwrap()).unwrap();
        (source, shell_arguments(suffix))
    })
}
