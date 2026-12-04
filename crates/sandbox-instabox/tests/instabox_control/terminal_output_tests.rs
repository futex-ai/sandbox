//! Verified transcript ranges, waiting execs, and missing logs.

use std::time::Duration;

use sandbox_interface::{Error, ResourceKind, SandboxTerminals, TerminalState};

use super::{
    runtime_timing_tests::ManualClock,
    support::{
        file_state::DownloadFault,
        state::MACHINE_ID,
        terminal_fixture::{
            TerminalFixture, command, create_request, gate_count, output_request, sandbox,
        },
        terminal_routes::log_key,
    },
};

#[tokio::test]
async fn terminal_output_preserves_offsets_size_and_overflow_and_checks_chunk_digest() {
    let fixture = TerminalFixture::start().await;
    let mut request = create_request();
    request.provider_log_limit = 8;
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    fixture.api.runtime(|runtime| {
        runtime.files.contents.insert(
            log_key(MACHINE_ID, &request.terminal_id.to_string()),
            b"01234567".to_vec(),
        );
    });
    let mut read = output_request(&terminal);
    read.provider_log_limit = 8;
    read.offset = 3;
    read.max_bytes = 2;
    let output = fixture.backend.read_terminal(read.clone()).await.unwrap();
    assert_eq!(output.bytes, b"34");
    assert_eq!(output.next_offset, 5);
    assert_eq!(output.total_size, 8);
    assert!(output.overflowed);
    read.offset = 10;
    let output = fixture.backend.read_terminal(read.clone()).await.unwrap();
    assert!(output.bytes.is_empty());
    assert_eq!(output.next_offset, 10);
    assert_eq!(output.total_size, 8);
    assert!(output.overflowed);
    fixture
        .api
        .runtime(|runtime| runtime.files.download_fault = Some(DownloadFault::SameSizeTamper));
    read.offset = 0;
    assert!(matches!(
        fixture.backend.read_terminal(read).await,
        Err(Error::BackendUnavailable { .. })
    ));
    fixture
        .api
        .runtime(|runtime| assert_eq!(runtime.active_attempts(), 0));
}

#[tokio::test]
async fn terminal_output_sends_one_waiting_identity_with_the_exact_offset_and_budget() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    fixture.api.runtime(|runtime| {
        runtime.files.contents.insert(
            log_key(MACHINE_ID, &request.terminal_id.to_string()),
            b"01234567".to_vec(),
        );
    });
    let before = fixture.api.captured().len();
    let mut read = output_request(&terminal);
    read.wait = Duration::from_secs(30);
    read.offset = 3;
    let clock = ManualClock::pause();
    let output = fixture.backend.read_terminal(read).await.unwrap();
    drop(clock);
    assert_eq!(output.bytes, b"34567");
    let captured = fixture.api.captured();
    let calls = &captured[before..];
    assert_eq!(gate_count(calls), 1);
    let identities = calls
        .iter()
        .filter(|row| command(row).contains(" terminal-identity"))
        .collect::<Vec<_>>();
    assert_eq!(identities.len(), 1);
    assert!(command(identities[0]).ends_with(" terminal-identity '3:30000'"));
    assert_eq!(identities[0].body["timeoutSeconds"], 31);
    assert_eq!(
        calls
            .iter()
            .filter(|row| command(row).ends_with(" read"))
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|row| row.path.contains("/files/content?"))
            .count(),
        1
    );
}

#[tokio::test]
async fn terminal_output_with_zero_byte_limit_reports_unread_size_in_one_export() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    let before = fixture.api.runtime(|runtime| {
        runtime.files.contents.insert(
            log_key(MACHINE_ID, &request.terminal_id.to_string()),
            b"01234567".to_vec(),
        );
        runtime.actions.len()
    });
    let mut read = output_request(&terminal);
    read.wait = Duration::from_secs(10);
    read.offset = 3;
    read.max_bytes = 0;
    let output = fixture.backend.read_terminal(read).await.unwrap();

    assert_eq!(output.state, TerminalState::Ready);
    assert!(output.bytes.is_empty());
    assert_eq!(output.next_offset, 3);
    assert_eq!(output.total_size, 8);
    fixture.api.runtime(|runtime| {
        let actions = &runtime.actions[before..];
        let identities = actions
            .iter()
            .filter(|&&action| action == "terminal-identity")
            .count();
        let exports = actions.iter().filter(|&&action| action == "read").count();
        assert_eq!((identities, exports), (1, 1));
    });
}

#[tokio::test]
async fn terminal_output_distinguishes_a_missing_ready_log_from_an_ended_terminal() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    fixture.api.runtime(|runtime| {
        runtime
            .files
            .contents
            .remove(&log_key(MACHINE_ID, &request.terminal_id.to_string()));
    });
    let mut read = output_request(&terminal);
    read.offset = 9;
    let output = fixture.backend.read_terminal(read.clone()).await.unwrap();
    assert_eq!(output.state, TerminalState::Ready);
    assert!(output.bytes.is_empty());
    assert_eq!(output.next_offset, 9);
    assert_eq!(output.total_size, 9);
    assert!(!output.overflowed);
    fixture
        .backend
        .close_terminal(sandbox(), terminal.provider_ref)
        .await
        .unwrap();
    assert!(matches!(
        fixture.backend.read_terminal(read).await,
        Err(Error::NotFound {
            resource: ResourceKind::Terminal
        })
    ));
}
