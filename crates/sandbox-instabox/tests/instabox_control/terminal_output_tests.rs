//! Verified transcript ranges, waiting execs, and missing logs.

use std::time::Duration;

use sandbox_interface::{
    Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, SandboxTerminals, TerminalState,
};
use serde_json::json;

use super::{
    runtime_timing_tests::ManualClock,
    support::{
        file_state::DownloadFault,
        runtime_routes::{exit, finished},
        state::MACHINE_ID,
        terminal_fixture::{TerminalFixture, command, create_request, gate_count, output_request},
        terminal_routes::{log_key, with_stdout},
        wire::Reply,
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
async fn terminal_output_reads_and_downloads_one_attempt_with_or_without_a_wait() {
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
    for (wait, budget_ms, timeout) in [(0, 0, 2), (30, 30_000, 32)] {
        let before = fixture.api.captured().len();
        let before_actions = fixture.api.runtime(|runtime| runtime.actions.len());
        let mut read = output_request(&terminal);
        read.wait = Duration::from_secs(wait);
        read.offset = 3;
        let clock = ManualClock::pause();
        let output = fixture.backend.read_terminal(read).await;
        drop(clock);
        assert!(
            matches!(&output, Ok(output) if output.bytes == b"34567"),
            "{output:?}"
        );
        let captured = fixture.api.captured();
        let calls = &captured[before..];
        assert_eq!(gate_count(calls), 1);
        fixture.api.runtime(|runtime| {
            assert_eq!(
                runtime.actions[before_actions..],
                ["bootstrap", "terminal-identity", "clean"]
            );
            assert_eq!(runtime.active_attempts(), 0);
        });
        let [(identity_index, identity)] = calls
            .iter()
            .enumerate()
            .filter(|(_, row)| command(row).contains(" terminal-identity"))
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        assert!(command(identity).ends_with(&format!(" terminal-identity '3:4096:{budget_ms}'")));
        assert_eq!(identity.body["timeoutSeconds"], timeout);
        let [(download_index, download)] = calls
            .iter()
            .enumerate()
            .filter(|(_, row)| row.path.contains("/files/content?"))
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let attempt = command(identity).rsplit(' ').nth(3).unwrap();
        let clean_index = calls
            .iter()
            .position(|row| command(row).ends_with(" clean"))
            .unwrap();
        assert_eq!(
            command(&calls[clean_index]).rsplit(' ').nth(2),
            Some(attempt)
        );
        assert!(download.path.contains(attempt));
        assert!(identity_index < download_index);
        assert!(download_index < clean_index);
    }
}

#[tokio::test]
async fn terminal_output_with_zero_byte_limit_reports_unread_size_in_one_read() {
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
    let result = fixture.backend.read_terminal(read).await;
    assert!(result.is_ok(), "{result:?}");
    let output = result.unwrap();

    assert_eq!(output.state, TerminalState::Ready);
    assert!(output.bytes.is_empty());
    assert_eq!(output.next_offset, 3);
    assert_eq!(output.total_size, 8);
    fixture.api.runtime(|runtime| {
        let actions = &runtime.actions[before..];
        assert_eq!(actions, ["bootstrap", "terminal-identity", "clean"]);
    });
}

#[tokio::test]
async fn terminal_output_reports_a_missing_log_as_terminal_absence_in_every_state() {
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
    for state in ["ready", "exited", "failed"] {
        fixture.api.runtime(|runtime| {
            let key = (MACHINE_ID.to_owned(), request.terminal_id.to_string());
            runtime.terminals.records.get_mut(&key).unwrap().wire["state"] = json!(state);
        });
        let result = fixture.backend.read_terminal(read.clone()).await;
        assert!(
            matches!(
                result,
                Err(Error::NotFound {
                    resource: ResourceKind::Terminal
                })
            ),
            "state {state}: {result:?}"
        );
    }
    assert_eq!(fixture.api.runtime(|runtime| runtime.active_attempts()), 0);
}

#[tokio::test]
async fn terminal_output_maps_only_confirmed_helper_errors() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    for code in [46, 49] {
        fixture
            .api
            .runtime(|runtime| runtime.terminals.identity_reply = Some(finished(code)));
        let result = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await;
        assert!(
            matches!(result, Err(Error::Internal(_))),
            "exit {code}: {result:?}"
        );
    }
    fixture
        .api
        .runtime(|runtime| runtime.terminals.identity_reply = Some(finished(47)));
    assert!(matches!(
        fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await,
        Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES
        })
    ));

    let mut interrupted = exit(44);
    interrupted["timedOut"] = json!(true);
    for reply in [
        with_stdout(44, "unexpected"),
        Reply::json(200, interrupted),
        finished(50),
    ] {
        fixture
            .api
            .runtime(|runtime| runtime.terminals.identity_reply = Some(reply));
        let result = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { .. })),
            "{result:?}"
        );
    }
    assert_eq!(fixture.api.runtime(|runtime| runtime.active_attempts()), 0);
}
