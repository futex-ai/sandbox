//! Bounded transcript windows, output polling, and staged export integrity.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{Error, ResourceKind, SandboxTerminals, TerminalState};
use serde_json::json;

use super::support::{
    Action, Fault, TerminalAction, download_reply,
    terminal_fixture::{self as terminal, actions, output_request, result, sandbox, update},
};

#[tokio::test]
async fn terminal_output_preserves_cursors_and_full_size_at_the_log_limit() {
    let fixture = terminal::start().await;
    assert_eq!(fixture.running().await, sandbox());
    let mut create = terminal::create_request();
    create.provider_log_limit = 8;
    let terminal = fixture
        .backend
        .create_terminal(create.clone())
        .await
        .unwrap();
    update(&fixture.server, create.terminal_id, |terminal| {
        terminal.transcript = Some(b"01234567".to_vec())
    });
    let mut request = output_request(&terminal);
    request.offset = 3;
    request.max_bytes = 2;
    request.provider_log_limit = 8;
    let output = fixture
        .backend
        .read_terminal(request.clone())
        .await
        .unwrap();
    assert_eq!(output.bytes, b"34");
    assert_eq!(output.next_offset, 5);
    assert_eq!(output.total_size, 8);
    assert_eq!(output.state, TerminalState::Ready);
    assert_eq!(output.exit_code, None);
    assert!(output.overflowed);

    request.offset = 10;
    let output = fixture.backend.read_terminal(request).await.unwrap();
    assert!(output.bytes.is_empty());
    assert_eq!(output.next_offset, 10);
    assert_eq!(output.total_size, 8);
    assert!(output.overflowed);
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_output_reads_a_large_transcript_in_two_verified_windows() {
    let fixture = terminal::start().await;
    assert_eq!(fixture.running().await, sandbox());
    let mut create = terminal::create_request();
    create.provider_log_limit = 300 * 1024;
    let terminal = fixture
        .backend
        .create_terminal(create.clone())
        .await
        .unwrap();
    let bytes: Vec<_> = (0..300 * 1024).map(|index| (index % 251) as u8).collect();
    update(&fixture.server, create.terminal_id, |terminal| {
        terminal.transcript = Some(bytes.clone())
    });
    let mut request = output_request(&terminal);
    request.max_bytes = 300 * 1024;
    request.provider_log_limit = create.provider_log_limit;
    let first = fixture
        .backend
        .read_terminal(request.clone())
        .await
        .unwrap();
    let split = 262_144;
    assert_eq!(first.bytes, bytes[..split]);
    assert_eq!(first.next_offset, 262_144);
    assert_eq!(first.total_size, 307_200);
    assert!(first.overflowed);
    request.offset = first.next_offset;
    let second = fixture.backend.read_terminal(request).await.unwrap();
    assert_eq!(second.bytes, bytes[split..]);
    assert_eq!(second.next_offset, 307_200);
    assert_eq!(second.total_size, 307_200);
    assert_eq!(fixture.server.file_download_sizes(), [262_144, 45_056]);
    assert_eq!(
        fixture
            .server
            .runtime_actions()
            .iter()
            .filter(|&&action| action == Action::Download)
            .count(),
        2
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_output_rejects_tampered_chunks_and_unsafe_exports() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    let transcript = b"private-bytes";
    update(&fixture.server, request.terminal_id, |terminal| {
        terminal.transcript = Some(transcript.to_vec())
    });
    let tampered = STANDARD.encode(b"private-fault");
    fixture.server.runtime_fault(
        Action::Download,
        Fault::DispatchedReply(download_reply(0, b"private-fault", false)),
    );
    let error = fixture
        .backend
        .read_terminal(output_request(&terminal))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    assert!(!format!("{error} {error:?}").contains(&tampered));
    assert!(!format!("{error} {error:?}").contains("private-bytes"));
    let premature = json!({"offset": 0, "data": STANDARD.encode(transcript), "status": "running"});
    fixture.server.runtime_fault(
        Action::Download,
        Fault::DispatchedReply(result(0, &premature.to_string(), "")),
    );
    assert!(matches!(
        fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await,
        Err(Error::BackendUnavailable { .. })
    ));
    fixture
        .server
        .terminals(|state| state.positional_export = true);
    assert!(matches!(
        fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await,
        Err(Error::BackendUnavailable { .. }),
    ));
    fixture
        .server
        .terminals(|state| state.positional_export = false);
    for (exit, expected) in [(46, "regular"), (47, "size")] {
        fixture.server.runtime_fault(
            Action::Terminal(TerminalAction::Read),
            Fault::Reply(result(exit, "", "")),
        );
        let error = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await
            .unwrap_err();
        let observed = match error {
            Error::FileNotRegular => "regular",
            Error::FileTooLarge { limit: 268_435_456 } => "size",
            _ => "unexpected",
        };
        assert_eq!(observed, expected);
    }
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_output_reports_a_missing_terminal_when_its_transcript_is_absent() {
    let fixture = terminal::start().await;
    let (create, terminal) = terminal::create(&fixture).await;
    update(&fixture.server, create.terminal_id, |terminal| {
        terminal.transcript = None
    });
    let mut request = output_request(&terminal);
    request.offset = 10;
    for state in [
        TerminalState::Ready,
        TerminalState::Exited,
        TerminalState::Failed,
    ] {
        update(&fixture.server, create.terminal_id, |terminal| {
            terminal.state = state
        });
        let read = fixture.backend.read_terminal(request.clone()).await;
        assert!(
            matches!(
                read,
                Err(Error::NotFound {
                    resource: ResourceKind::Terminal
                })
            ),
            "{state:?}: {read:?}"
        );
    }
    assert!(!fixture.server.runtime_calls().contains(&Action::Download));
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_output_returns_retained_bytes_after_failed_capture() {
    let fixture = terminal::start().await;
    let (create, terminal) = terminal::create(&fixture).await;
    update(&fixture.server, create.terminal_id, |terminal| {
        terminal.state = TerminalState::Failed;
        terminal.transcript = Some(b"private transcript".to_vec());
    });
    let mut request = output_request(&terminal);
    request.wait = Duration::from_secs(30);
    let read = fixture
        .backend
        .read_terminal(request.clone())
        .await
        .unwrap();
    assert_eq!(read.state, TerminalState::Failed);
    assert_eq!(read.bytes, b"private transcript");
    assert_eq!(read.total_size, 18);
    assert_eq!(read.next_offset, 18);
    assert!(!format!("{read:?} {read:#?}").contains("private transcript"));
    request.offset = read.next_offset;
    let before = actions(&fixture.server).len();
    let end = fixture.backend.read_terminal(request).await.unwrap();
    assert_eq!(end.state, TerminalState::Failed);
    assert_eq!(end.next_offset, 18);
    assert!(end.bytes.is_empty());
    assert_eq!(
        &actions(&fixture.server)[before..],
        [TerminalAction::Identity, TerminalAction::Read]
    );
}

#[tokio::test]
async fn terminal_output_poll_reuses_attempts_until_bytes_arrive() {
    let fixture = terminal::start().await;
    let (create, terminal) = terminal::create(&fixture).await;
    let before = fixture.server.manifests().len();
    let mut read = output_request(&terminal);
    read.wait = Duration::from_secs(30);
    let arrive = async {
        fixture
            .server
            .wait_action(Action::Terminal(TerminalAction::Read), 1)
            .await;
        update(&fixture.server, create.terminal_id, |terminal| {
            terminal.transcript = Some(b"arrived".to_vec())
        });
    };
    let (read, ()) = tokio::join!(fixture.backend.read_terminal(read), arrive);
    let read = read.unwrap();
    assert_eq!(read.bytes, b"arrived");
    assert_eq!(read.next_offset, 7);
    assert_eq!(read.total_size, 7);
    assert_eq!(read.state, TerminalState::Ready);
    assert!(
        actions(&fixture.server)
            .iter()
            .filter(|&&action| action == TerminalAction::Read)
            .count()
            >= 2
    );
    let manifests = fixture.server.manifests();
    let operations: Vec<_> = manifests[before..]
        .iter()
        .map(|value| value["operation"].as_str().unwrap())
        .collect();
    assert_eq!(operations, ["terminal_identity", "read"]);
    assert_eq!(fixture.server.pending_attempts(), 0);
}
