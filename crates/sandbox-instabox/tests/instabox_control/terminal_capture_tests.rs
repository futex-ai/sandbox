//! Failed transcript capture remains inspectable and readable, while input is fenced.

use std::time::Duration;

use sandbox_interface::{BackendTerminal, Error, SandboxTerminals, TerminalState};
use serde_json::json;

use super::support::{
    state::MACHINE_ID,
    terminal_fixture::{TerminalFixture, create_request, input_request, output_request, sandbox},
    terminal_routes::log_key,
};

#[tokio::test]
async fn terminal_inspection_reports_failed_capture() {
    let fixture = TerminalFixture::start().await;
    let terminal = failed_capture(&fixture).await;
    let inspection = fixture
        .backend
        .inspect_terminal(sandbox(), terminal.provider_ref.clone())
        .await
        .unwrap();
    assert_eq!(inspection.provider_ref, terminal.provider_ref);
    assert_eq!(inspection.state, TerminalState::Failed);
}

#[tokio::test]
async fn terminal_output_retains_bytes_after_failed_capture() {
    let fixture = TerminalFixture::start().await;
    let terminal = failed_capture(&fixture).await;
    let mut read = output_request(&terminal);
    let output = fixture.backend.read_terminal(read.clone()).await.unwrap();
    assert_eq!(output.state, TerminalState::Failed);
    assert_eq!(output.bytes, b"retained output");
    assert_eq!(output.next_offset, 15);
    assert_eq!(output.total_size, 15);

    read.offset = output.next_offset;
    read.wait = Duration::from_secs(10);
    let before = fixture.api.runtime(|runtime| runtime.actions.len());
    let end = fixture.backend.read_terminal(read).await.unwrap();
    assert_eq!(end.state, TerminalState::Failed);
    assert!(end.bytes.is_empty());
    assert_eq!(end.next_offset, 15);
    fixture.api.runtime(|runtime| {
        assert_eq!(
            runtime.actions[before..]
                .iter()
                .filter(|&&action| action == "terminal-identity")
                .count(),
            1
        );
    });
}

#[tokio::test]
async fn terminal_input_refuses_failed_capture_before_dispatch() {
    let fixture = TerminalFixture::start().await;
    let terminal = failed_capture(&fixture).await;
    let result = fixture
        .backend
        .write_terminal(input_request(&terminal, b"must not send"))
        .await;
    assert!(matches!(
        result,
        Err(Error::TerminalStateConflict {
            state: TerminalState::Failed
        })
    ));
    fixture.api.runtime(|runtime| {
        assert!(runtime.terminals.inputs.is_empty());
        assert!(!runtime.actions.contains(&"terminal-input"));
    });
}

async fn failed_capture(fixture: &TerminalFixture) -> BackendTerminal {
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    fixture.api.runtime(|runtime| {
        let key = (MACHINE_ID.to_owned(), request.terminal_id.to_string());
        runtime.terminals.records.get_mut(&key).unwrap().wire["state"] = json!("failed");
        runtime
            .files
            .contents
            .insert(log_key(MACHINE_ID, &key.1), b"retained output".to_vec());
    });
    terminal
}
