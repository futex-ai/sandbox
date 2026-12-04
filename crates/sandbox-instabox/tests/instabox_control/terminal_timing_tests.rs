//! The terminal timeout reserves use the caller's absolute clock.

use std::time::Duration;

use sandbox_interface::{Error, SandboxTerminals, TerminalState};
use tokio::time::advance;

use super::{
    runtime_timing_tests::ManualClock,
    support::{
        resumable::MACHINE_PATH,
        state::MACHINE_ID,
        terminal_fixture::{
            TerminalFixture, create_request, input_request, output_request, terminal_inputs,
        },
        terminal_routes::log_key,
        wire::{Body, Reply, ReplyHold},
    },
};

#[tokio::test]
async fn terminal_output_stops_dispatch_at_the_execution_cutoff() {
    for (spent_ms, completes) in [(13_899, true), (13_900, false)] {
        let fixture = TerminalFixture::start().await;
        let terminal = fixture
            .backend
            .create_terminal(create_request())
            .await
            .unwrap();
        let mut reply = Reply::json(200, fixture.api.machine(MACHINE_ID));
        let hold = ReplyHold::default();
        let Body::Fixed(bytes) = reply.body else {
            panic!("expected a fixed machine reply");
        };
        reply.body = Body::HeadHeld {
            bytes,
            hold: hold.clone(),
        };
        fixture.api.reply_once("GET", MACHINE_PATH, reply);
        let before = fixture.api.runtime(|runtime| runtime.actions.len());
        let backend = fixture.backend;
        let clock = ManualClock::pause();
        let mut caller =
            tokio::spawn(async move { backend.read_terminal(output_request(&terminal)).await });
        tokio::select! {
            () = hold.received.notified() => (),
            result = &mut caller => panic!("terminal call returned before access: {result:?}"),
        }
        assert!(!caller.is_finished());
        advance(Duration::from_millis(spent_ms)).await;
        hold.resume.notify_one();
        let result = caller.await.unwrap();
        drop(clock);
        let actions = fixture
            .api
            .runtime(|runtime| runtime.actions[before..].to_vec());
        let expected = if completes {
            ["bootstrap", "terminal-identity", "clean"].as_slice()
        } else {
            [].as_slice()
        };
        let actual = match result {
            Ok(output) if output.bytes.is_empty() => true,
            Err(Error::BackendUnavailable { .. }) => false,
            other => panic!("unexpected terminal output: {other:?}"),
        };
        assert_eq!(actual, completes);
        assert_eq!(actions, expected);
    }
}

#[tokio::test]
async fn terminal_output_accepts_a_reply_after_the_wait_only_before_the_cutoff() {
    for (after_wait_ms, completes) in [(13_899, true), (13_900, false)] {
        let fixture = TerminalFixture::start().await;
        let create = create_request();
        let terminal = fixture
            .backend
            .create_terminal(create.clone())
            .await
            .unwrap();
        let hold = ReplyHold::default();
        fixture.api.runtime(|runtime| {
            runtime.files.contents.insert(
                log_key(MACHINE_ID, &create.terminal_id.to_string()),
                b"output".to_vec(),
            );
            runtime.terminals.identity_hold = Some(hold.clone());
        });
        let mut read = output_request(&terminal);
        read.wait = Duration::from_secs(5);
        let reply_time = read.wait + Duration::from_millis(after_wait_ms);
        let _clock = ManualClock::pause();
        let mut caller = tokio::spawn(async move { fixture.backend.read_terminal(read).await });
        tokio::select! {
            () = hold.received.notified() => (),
            result = &mut caller => panic!("terminal call returned before the helper reply: {result:?}"),
        }
        assert!(!caller.is_finished());
        advance(reply_time).await;
        hold.resume.notify_one();
        let actual = match caller.await.unwrap() {
            Ok(output) if output.state == TerminalState::Ready && output.bytes == b"output" => true,
            Err(Error::BackendUnavailable { .. }) => false,
            other => panic!("unexpected terminal output: {other:?}"),
        };
        assert_eq!(actual, completes, "{after_wait_ms} ms after the wait");
    }
}

#[tokio::test]
async fn terminal_input_stops_before_dispatch_inside_its_return_reserve() {
    for (spent_ms, completes, expected_dispatches) in [(34_999, true, 1), (35_000, false, 0)] {
        let fixture = TerminalFixture::start().await;
        let terminal = fixture
            .backend
            .create_terminal(create_request())
            .await
            .unwrap();
        let request = input_request(&terminal, &vec![7; 786_433]);
        let hold = ReplyHold::default();
        fixture
            .api
            .runtime(|runtime| runtime.files.upload_hold = Some(hold.clone()));
        let backend = fixture.backend;
        let _clock = ManualClock::pause();
        let mut caller = tokio::spawn(async move { backend.write_terminal(request).await });
        tokio::select! {
            () = hold.received.notified() => (),
            result = &mut caller => panic!("terminal call returned before upload: {result:?}"),
        }
        assert!(!caller.is_finished());
        advance(Duration::from_millis(spent_ms)).await;
        hold.resume.notify_one();
        let actual = match caller.await.unwrap() {
            Ok(()) => true,
            Err(Error::BackendUnavailable { .. }) => false,
            other => panic!("unexpected terminal input result: {other:?}"),
        };
        assert_eq!(actual, completes, "{spent_ms} ms before upload returned");
        assert_eq!(
            terminal_inputs(&fixture.api.captured()).len(),
            expected_dispatches
        );
        assert_eq!(fixture.api.runtime(|runtime| runtime.active_attempts()), 0);
    }
}
