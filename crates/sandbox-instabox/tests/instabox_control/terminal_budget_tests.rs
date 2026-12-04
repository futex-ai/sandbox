//! Terminal operations at provider exec latency and with a stalled cleanup.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{SandboxTerminals, TerminalState};
use tokio::{
    sync::Notify,
    time::{advance, timeout},
};

use super::{
    runtime_timing_tests::ManualClock,
    support::{
        runtime_state::ExecReplyDelays,
        terminal_fixture::{
            TerminalFixture, command, create_request, expected_ref, input_request, output_request,
            sandbox,
        },
        wire::ReplyHold,
    },
};

#[tokio::test]
async fn terminal_operations_succeed_at_assumed_exec_latency() {
    let fixture = TerminalFixture::start().await;
    // ManualClock prevents socket I/O from triggering a jump to a client timer.
    // The server advances time before each exec reply.
    let _clock = ManualClock::pause();
    fixture.api.runtime(|runtime| {
        runtime.exec_reply_delays = Some(ExecReplyDelays {
            bootstrap: Duration::from_secs(6),
            other: Duration::from_secs(3),
        });
    });

    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    assert_eq!(terminal.provider_ref, expected_ref(request.terminal_id));
    assert_eq!(terminal.state, TerminalState::Ready);
    assert_clean_attempts(
        &fixture,
        &[
            "bootstrap",
            "terminal-identity",
            "clean",
            "bootstrap",
            "terminal-supervise",
            "bootstrap",
            "terminal-identity",
            "clean",
        ],
    );

    assert_eq!(
        fixture
            .backend
            .recover_terminal_create(request)
            .await
            .unwrap(),
        Some(terminal.clone())
    );
    assert_clean_attempts(&fixture, &["bootstrap", "terminal-identity", "clean"]);

    assert_eq!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap(),
        terminal
    );
    assert_clean_attempts(&fixture, &["bootstrap", "terminal-identity", "clean"]);

    fixture
        .backend
        .write_terminal(input_request(&terminal, b"output"))
        .await
        .unwrap();
    assert_clean_attempts(
        &fixture,
        &[
            "bootstrap",
            "terminal-identity",
            "clean",
            "bootstrap",
            "terminal-input",
            "clean",
        ],
    );

    let output = fixture
        .backend
        .read_terminal(output_request(&terminal))
        .await
        .unwrap();
    assert_eq!(output.bytes, b"output");
    assert_eq!(output.state, TerminalState::Ready);
    assert_clean_attempts(&fixture, &["bootstrap", "terminal-identity", "clean"]);

    fixture
        .backend
        .close_terminal(sandbox(), terminal.provider_ref)
        .await
        .unwrap();
    assert_clean_attempts(&fixture, &["bootstrap", "terminal-close", "clean"]);

    fixture
        .backend
        .clean_restored_terminals(sandbox())
        .await
        .unwrap();
    assert_clean_attempts(
        &fixture,
        &["bootstrap", "terminal-restore-cleanup", "clean"],
    );
    fixture
        .api
        .runtime(|runtime| assert!(runtime.terminals.records.is_empty()));
}

fn assert_clean_attempts(fixture: &TerminalFixture, actions: &[&str]) {
    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.actions, actions);
        assert_eq!(runtime.active_attempts(), 0);
        runtime.actions.clear();
    });
}

#[tokio::test]
async fn terminal_inspect_succeeds_and_abandons_staging_when_cleanup_times_out() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    let hold = ReplyHold::default();
    let (before, cleaned) = fixture.api.runtime(|runtime| {
        runtime.cleanup_hold = Some(hold.clone());
        runtime.cleaned = Arc::new(Notify::new());
        (runtime.actions.len(), runtime.cleaned.clone())
    });

    let inspected = {
        let _clock = ManualClock::pause();
        let backend = fixture.backend;
        let reference = terminal.provider_ref.clone();
        let mut caller =
            tokio::spawn(async move { backend.inspect_terminal(sandbox(), reference).await });
        tokio::select! {
            () = hold.received.notified() => (),
            result = &mut caller => panic!("terminal inspection returned before clean: {result:?}"),
        }
        fixture.api.runtime(|runtime| {
            assert_eq!(
                runtime.actions[before..],
                ["bootstrap", "terminal-identity", "clean"]
            );
            assert_eq!(runtime.active_attempts(), 1);
        });
        let captured = fixture.api.captured();
        let cleanup = captured.last().unwrap();
        assert!(command(cleanup).ends_with(" clean"));
        assert_eq!(cleanup.body["timeoutSeconds"], 5);

        advance(Duration::from_millis(4_999)).await;
        assert!(!caller.is_finished());
        advance(Duration::from_millis(2)).await;
        caller.await.unwrap().unwrap()
    };
    assert_eq!(inspected, terminal);
    timeout(Duration::from_secs(10), cleaned.notified())
        .await
        .expect("the abandon exec did not remove staging");
    hold.resume.notify_one();
    fixture.api.runtime(|runtime| {
        assert_eq!(
            runtime.actions[before..],
            ["bootstrap", "terminal-identity", "clean", "abandon"]
        );
        assert_eq!(runtime.active_attempts(), 0);
    });
}
