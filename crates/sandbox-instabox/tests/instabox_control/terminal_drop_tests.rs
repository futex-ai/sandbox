//! Cancelling a terminal call leaves bounded cleanup ownership.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{Error, SandboxTerminals};
use tokio::{sync::Notify, time::timeout};

use super::support::{
    state::{MACHINE_ID, provider_error},
    terminal_fixture::{TerminalFixture, create_request, input_request, output_request},
    terminal_routes::log_key,
    wire::ReplyHold,
};

async fn signaled(signal: &Notify) {
    assert!(
        timeout(Duration::from_secs(10), signal.notified())
            .await
            .is_ok(),
        "the provider did not signal the expected request",
    );
}

#[tokio::test]
async fn dropping_terminal_input_during_upload_cleans_without_dispatch() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    let request = input_request(&terminal, &vec![9; 786_433]);
    let hold = ReplyHold::default();
    fixture
        .api
        .runtime(|runtime| runtime.files.upload_hold = Some(hold.clone()));
    let backend = fixture.backend;
    let caller = tokio::spawn(async move { backend.write_terminal(request).await });
    signaled(&hold.received).await;
    let cleaned = fixture.api.runtime(|runtime| {
        runtime.cleaned = Arc::new(Notify::new());
        runtime.cleaned.clone()
    });
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    assert_eq!(fixture.api.runtime(|runtime| runtime.active_attempts()), 1);
    hold.resume.notify_one();
    signaled(&cleaned).await;
    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.active_attempts(), 0);
        assert!(!runtime.actions.contains(&"terminal-input"));
        assert!(runtime.terminals.inputs.is_empty());
    });
}

#[tokio::test]
async fn terminal_input_abandons_staging_when_clean_is_refused() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    let request = input_request(&terminal, &vec![9; 786_433]);
    let hold = ReplyHold::default();
    let before = fixture.api.runtime(|runtime| {
        runtime.files.upload_hold = Some(hold.clone());
        runtime.actions.len()
    });
    let backend = fixture.backend;
    let caller = tokio::spawn(async move { backend.write_terminal(request).await });
    signaled(&hold.received).await;
    let cleaned = fixture.api.runtime(|runtime| {
        assert_eq!(runtime.active_attempts(), 1);
        runtime.terminals.input_blocked =
            Some(provider_error(429, "quota_exceeded", true, None, None));
        runtime.files.cleanup_refusal = Some((429, "quota_exceeded"));
        runtime.cleaned = Arc::new(Notify::new());
        runtime.cleaned.clone()
    });
    hold.resume.notify_one();
    assert!(matches!(
        caller.await.unwrap(),
        Err(Error::BackendUnavailable { .. })
    ));
    signaled(&cleaned).await;
    fixture.api.runtime(|runtime| {
        assert_eq!(
            runtime.actions[before..],
            [
                "bootstrap",
                "terminal-identity",
                "clean",
                "bootstrap",
                "terminal-input",
                "clean",
                "abandon",
            ]
        );
        assert_eq!(runtime.active_attempts(), 0);
        assert!(runtime.terminals.inputs.is_empty());
    });
}

#[tokio::test]
async fn dropping_terminal_output_during_the_combined_reply_abandons_its_chunks() {
    let fixture = TerminalFixture::start().await;
    let create = create_request();
    let terminal = fixture
        .backend
        .create_terminal(create.clone())
        .await
        .unwrap();
    let mut request = output_request(&terminal);
    request.wait = Duration::from_secs(30);
    let hold = ReplyHold::default();
    let before = fixture.api.runtime(|runtime| {
        runtime.files.contents.insert(
            log_key(MACHINE_ID, &create.terminal_id.to_string()),
            b"captured bytes".to_vec(),
        );
        runtime.terminals.identity_hold = Some(hold.clone());
        runtime.actions.len()
    });
    let backend = fixture.backend;
    let caller = tokio::spawn(async move { backend.read_terminal(request).await });
    signaled(&hold.received).await;
    let cleaned = fixture.api.runtime(|runtime| {
        assert_eq!(runtime.active_attempts(), 1);
        assert_eq!(runtime.staged_chunk_bytes(), 14);
        runtime.cleaned = Arc::new(Notify::new());
        runtime.cleaned.clone()
    });
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    signaled(&cleaned).await;
    hold.resume.notify_one();
    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.active_attempts(), 0);
        assert_eq!(
            runtime.actions[before..],
            ["bootstrap", "terminal-identity", "abandon"]
        );
    });
    assert!(
        !fixture
            .api
            .captured()
            .iter()
            .any(|row| row.path.contains("/files/content?"))
    );
}
