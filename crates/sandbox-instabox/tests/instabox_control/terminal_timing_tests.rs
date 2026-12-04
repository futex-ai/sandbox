//! The terminal timeout reserves use the caller's absolute clock.

use std::time::Duration;

use sandbox_interface::{Error, SandboxTerminals};
use tokio::time::advance;

use super::{
    runtime_timing_tests::ManualClock,
    support::{
        resumable::MACHINE_PATH,
        state::MACHINE_ID,
        terminal_fixture::{
            TerminalFixture, create_request, input_request, output_request, terminal_inputs,
        },
        wire::{Body, Reply, ReplyHold},
    },
};

#[tokio::test]
async fn terminal_output_stops_dispatch_at_the_identity_cutoff() {
    for (spent_ms, completes) in [(899, true), (900, false)] {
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
            [
                "bootstrap",
                "terminal-identity",
                "clean",
                "bootstrap",
                "read",
                "clean",
            ]
            .as_slice()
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
async fn terminal_input_stops_before_dispatch_inside_its_return_reserve() {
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
    let clock = ManualClock::pause();
    let mut caller = tokio::spawn(async move { backend.write_terminal(request).await });
    tokio::select! {
        () = hold.received.notified() => (),
        result = &mut caller => panic!("terminal call returned before upload: {result:?}"),
    }
    assert!(!caller.is_finished());
    advance(Duration::from_secs(26)).await;
    hold.resume.notify_one();
    let result = caller.await.unwrap();
    drop(clock);
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    assert!(terminal_inputs(&fixture.api.captured()).is_empty());
    assert_eq!(fixture.api.runtime(|runtime| runtime.active_attempts()), 0);
}
