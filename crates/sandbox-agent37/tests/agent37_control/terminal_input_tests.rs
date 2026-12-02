//! Terminal input staging, acknowledgment, and mutation fences.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{Error, ProviderRef, SandboxTerminals, TerminalState};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::support::{
    Action, Fault, TerminalAction, manual_time,
    terminal_fixture::{
        self as terminal, BOOT, PID, START, actions, input_request, output_request, result,
        sandbox, update,
    },
};

const INPUT: &[u8] = b"private-terminal-input\0\xff";

#[tokio::test]
async fn terminal_input_stages_exact_binary_and_empty_payloads() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    let bytes: Vec<_> = (0..200 * 1024).map(|index| index as u8).collect();
    let before = fixture.server.requests().len();
    manual_time(async {
        fixture
            .backend
            .write_terminal(input_request(&terminal, &bytes))
            .await
            .unwrap();
        fixture
            .backend
            .write_terminal(input_request(&terminal, &[]))
            .await
            .unwrap();
    })
    .await;

    let requests = fixture.server.requests();
    let plain_digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let plain_chunks: Vec<_> = bytes
        .chunks(65_536)
        .map(|chunk| STANDARD.encode(chunk))
        .collect();
    let commands: Vec<_> = requests[before..]
        .iter()
        .filter_map(|call| call.body["command"].as_str())
        .collect();
    assert_eq!(
        (
            commands
                .iter()
                .any(|command| plain_chunks.iter().any(|chunk| command.contains(chunk))),
            commands
                .iter()
                .any(|command| command.contains(&plain_digest)),
        ),
        (false, false),
        "terminal exec arguments exposed a plain chunk or digest"
    );
    fixture.server.terminals(|state| {
        assert_eq!(state.inputs, [bytes, Vec::new()]);
        assert_eq!(
            state.input_chunks,
            [
                (0, 65_536),
                (65_536, 65_536),
                (131_072, 65_536),
                (196_608, 8192),
                (0, 0),
            ]
        );
        assert_eq!(state.input_budgets[0], 27_000);
        assert_eq!(state.input_budgets[1], 26_000);
    });
    assert_eq!(
        requests[before..]
            .iter()
            .filter(|call| call.method == "GET")
            .count(),
        2
    );
    for manifest in fixture
        .server
        .manifests()
        .into_iter()
        .filter(|manifest| manifest["operation"] == "terminal_input")
    {
        assert_eq!(manifest["terminal_id"], request.terminal_id.to_string());
        assert_eq!(
            manifest["expected"],
            json!({"boot_id": BOOT, "pid": PID, "start": START})
        );
    }
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_input_refuses_an_unconfirmed_key_before_staging() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    let key = STANDARD.encode([0x42; 32]);
    for reply in [
        result(1, &key, ""),
        result(0, &key, "private-key-diagnostic"),
        result(0, "private-key-invalid-base64", ""),
        result(0, &STANDARD.encode([0x42; 31]), ""),
        result(0, &STANDARD.encode([0x42; 33]), ""),
    ] {
        fixture.server.runtime_fault(
            Action::Terminal(TerminalAction::InputKey),
            Fault::Reply(reply),
        );
        let error = fixture
            .backend
            .write_terminal(input_request(&terminal, INPUT))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::BackendUnavailable { .. }));
        let diagnostic = format!("{error} {error:?}");
        assert!(!diagnostic.contains(&key));
        assert!(!diagnostic.contains("private-key-"));
        assert_eq!(fixture.server.pending_attempts(), 0);
    }
    assert!(!fixture.server.runtime_calls().iter().any(|call| matches!(
        call,
        Action::Terminal(TerminalAction::StageInput | TerminalAction::Input)
    )));
}

#[tokio::test]
async fn terminal_input_staging_failure_abandons_the_partial_without_dispatch() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    fixture.server.runtime_fault(
        Action::Terminal(TerminalAction::StageInput),
        Fault::DispatchedReply(result(1, "", "private-stage-failure")),
    );
    let bytes = vec![b'x'; 200 * 1024];
    let error = fixture
        .backend
        .write_terminal(input_request(&terminal, &bytes))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    assert!(!format!("{error} {error:?}").contains("private-stage-failure"));
    assert!(
        !fixture
            .server
            .runtime_calls()
            .contains(&Action::Terminal(TerminalAction::Input))
    );
    fixture
        .server
        .terminals(|state| assert_eq!(state.input_chunks, [(0, 65_536)]));
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_input_refuses_exited_and_failed_records_before_staging() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    for state in [TerminalState::Exited, TerminalState::Failed] {
        update(&fixture.server, request.terminal_id, |terminal| {
            terminal.state = state
        });
        let error = fixture
            .backend
            .write_terminal(input_request(&terminal, INPUT))
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::TerminalStateConflict { state: observed } if observed == state)
        );
    }
    assert!(!fixture.server.runtime_calls().iter().any(|call| matches!(
        call,
        Action::Terminal(
            TerminalAction::InputKey | TerminalAction::StageInput | TerminalAction::Input
        )
    )));
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_close_fences_mutations_and_retains_transcript_after_repeated_close() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    let wrong = ProviderRef::new(format!(
        "agent37-pty-v1:{}:{PID}:{}:{BOOT}",
        request.terminal_id, 0
    ));
    assert!(matches!(
        fixture.backend.close_terminal(sandbox(), wrong).await,
        Err(Error::Internal(_))
    ));
    assert_eq!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap()
            .state,
        TerminalState::Ready
    );
    fixture
        .backend
        .write_terminal(input_request(&terminal, INPUT))
        .await
        .unwrap();
    for _ in 0..2 {
        fixture
            .backend
            .close_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap();
    }
    let read = fixture
        .backend
        .read_terminal(output_request(&terminal))
        .await
        .unwrap();
    assert_eq!(read.bytes, INPUT);
    assert_eq!(read.state, TerminalState::Exited);
    assert!(!format!("{read:?} {read:#?} {terminal:?}").contains("private-terminal-input"));
    assert!(!format!("{terminal:?}").contains(&terminal.provider_log_path));
    assert_eq!(
        actions(&fixture.server)
            .iter()
            .filter(|&&action| action == TerminalAction::Close)
            .count(),
        3
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}
