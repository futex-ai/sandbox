//! Failed capture reports from the trusted terminal helper.

use std::time::Duration;

use sandbox_interface::{BackendTerminal, Error, SandboxTerminals, TerminalState};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    state::CAPTURE_SOURCE,
    terminal_fixture::{create_request, input_request, output_request, sandbox, terminal_test},
};

terminal_test!(terminal_inspection_reports_failed_capture, fixture, {
    let terminal = failed_capture(&fixture).await;
    let inspection = fixture
        .backend
        .inspect_terminal(sandbox(), terminal.provider_ref.clone())
        .await
        .expect("inspection must accept the failed capture report");
    assert_eq!(inspection.provider_ref, terminal.provider_ref);
    assert_eq!(inspection.state, TerminalState::Failed);
});

terminal_test!(
    terminal_output_retains_bytes_after_failed_capture,
    fixture,
    {
        let terminal = failed_capture(&fixture).await;
        fixture.state.lock().unwrap().runtime.files.insert(
            terminal.provider_log_path.clone(),
            b"retained output".to_vec(),
        );

        let mut read = output_request(&terminal);
        let output = fixture
            .backend
            .read_terminal(read.clone())
            .await
            .expect("failed capture must keep its output readable");
        assert_eq!(output.state, TerminalState::Failed);
        assert_eq!(output.bytes, b"retained output");
        assert_eq!(output.next_offset, 15);
        assert_eq!(output.total_size, 15);

        read.offset = output.next_offset;
        read.wait = Duration::from_secs(10);
        let before = fixture.state.lock().unwrap().runtime.actions.len();
        let end = fixture.backend.read_terminal(read).await.unwrap();
        assert_eq!(end.state, TerminalState::Failed);
        assert!(end.bytes.is_empty());
        assert_eq!(end.next_offset, 15);
        assert_eq!(
            fixture.state.lock().unwrap().runtime.actions[before..]
                .iter()
                .filter(|action| *action == "terminal-identity")
                .count(),
            1,
            "a failed terminal must not poll for future output"
        );
    }
);

terminal_test!(
    terminal_input_refuses_failed_capture_before_dispatch,
    fixture,
    {
        let terminal = failed_capture(&fixture).await;
        let result = fixture
            .backend
            .write_terminal(input_request(&terminal, b"must not be sent"))
            .await;
        assert!(
            matches!(
                result,
                Err(Error::TerminalStateConflict {
                    state: TerminalState::Failed
                })
            ),
            "unexpected input result: {result:?}"
        );
        let state = fixture.state.lock().unwrap();
        assert!(state.runtime.terminals.inputs.is_empty());
        assert!(
            !state
                .runtime
                .actions
                .iter()
                .any(|action| action == "terminal-input")
        );
    }
);

async fn failed_capture(fixture: &Fixture) -> BackendTerminal {
    let request = create_request();
    let key = (CAPTURE_SOURCE.to_owned(), request.terminal_id.to_string());
    let terminal = fixture.backend.create_terminal(request).await.unwrap();
    let mut state = fixture.state.lock().unwrap();
    state.runtime.terminals.records.get_mut(&key).unwrap()["state"] = json!("failed");
    terminal
}
