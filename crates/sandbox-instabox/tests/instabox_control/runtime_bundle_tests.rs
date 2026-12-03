//! Inline and staged process bundles delivered through the public process API.

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use sandbox_interface::{
    BackendStreamProcessRequest, Error, PROCESS_RUN_MAX_ARGV_BYTES, ProcessStreamEvent,
    ProcessStreamOutcome, SandboxProcesses,
};

use super::{
    runtime_process_tests::request,
    support::{file_state::UploadFault, fixture::Fixture, wire::ReplyHold},
};

const STDIN_LIMIT: usize = 1024 * 1024;
const INLINE_BUNDLE_LIMIT: usize = 768 * 1024;

fn escaped_argv_at_the_contract_limit() -> BackendStreamProcessRequest {
    let mut request = request();
    request.args = vec!["\u{1}".repeat(PROCESS_RUN_MAX_ARGV_BYTES - request.command.len())];
    request
}

async fn completes(fixture: &Fixture, request: BackendStreamProcessRequest) {
    let events = fixture
        .backend()
        .stream_process(request)
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::Completed
        ))
    );
}

#[tokio::test]
async fn contract_valid_process_argv_uses_verified_staged_bundle_when_base64_exceeds_stdin() {
    let fixture = Fixture::start().await;
    let request = escaped_argv_at_the_contract_limit();
    let args = request.args.clone();
    completes(&fixture, request).await;
    let captured = fixture.captured();
    let [_, bootstrap, upload, supervise, ..] = captured.as_slice() else {
        panic!("expected bootstrap, staged upload, and supervision");
    };
    let cmd = bootstrap.body["cmd"].as_str().unwrap();
    assert!(cmd.contains(" boundary_entry ") && !cmd.contains("base64 -d >"));
    assert!(bootstrap.body.get("stdin").is_none());
    assert_eq!(upload.method, "PUT");
    assert!(upload.path.contains("bundle.json"));
    assert!(upload.raw_body.len() > INLINE_BUNDLE_LIMIT);
    assert!(
        supervise.body["cmd"]
            .as_str()
            .unwrap()
            .ends_with(" supervise detached")
    );
    assert_eq!(captured.iter().filter(|row| row.method == "PUT").count(), 1);
    fixture.runtime(|state| {
        assert_eq!(state.manifests[0]["args"], serde_json::json!(args));
        assert_eq!(state.active_attempts(), 0);
    });
}

#[tokio::test]
async fn an_exact_stdin_limit_bundle_stays_inline_and_one_more_byte_stages_it() {
    let fixture = Fixture::start().await;
    let mut request = request();
    request.args = vec![String::new()];
    completes(&fixture, request.clone()).await;
    let captured = fixture.captured();
    let empty_bundle = STANDARD
        .decode(captured[1].body["stdin"].as_str().unwrap())
        .unwrap();
    let padding = INLINE_BUNDLE_LIMIT - empty_bundle.len();
    request.args[0] = "\u{1}".repeat(padding / 6) + &"x".repeat(padding % 6);

    completes(&fixture, request.clone()).await;
    let previous_count = captured.len();
    let captured = fixture.captured();
    let inline = &captured[previous_count..];
    assert!(inline.iter().all(|row| row.method != "PUT"));
    assert_eq!(inline[1].body["stdin"].as_str().unwrap().len(), STDIN_LIMIT);

    request.args[0].push('x');
    completes(&fixture, request).await;
    let previous_count = captured.len();
    let captured = fixture.captured();
    let staged = &captured[previous_count..];
    assert!(staged[1].body.get("stdin").is_none());
    assert_eq!(staged[2].method, "PUT");
    assert!(staged[2].path.contains("bundle.json"));
    assert_eq!(staged[2].raw_body.len(), INLINE_BUNDLE_LIMIT + 1);
}

#[tokio::test]
async fn unverified_bundle_upload_abandons_before_supervision() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| state.files.upload_fault = Some(UploadFault::Digest));
    let result = fixture
        .backend()
        .stream_process(escaped_argv_at_the_contract_limit())
        .await;
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    assert_abandoned(&fixture);
}

#[tokio::test]
async fn cancelling_a_pending_bundle_upload_abandons_before_supervision() {
    let fixture = Fixture::start().await;
    let hold = ReplyHold::default();
    let cleaned = fixture.runtime(|state| {
        state.files.upload_hold = Some(hold.clone());
        state.cleaned.clone()
    });
    let backend = fixture.backend();
    let pending = tokio::spawn(async move {
        backend
            .stream_process(escaped_argv_at_the_contract_limit())
            .await
    });
    tokio::select! {
        () = hold.received.notified() => (),
        _ = tokio::time::sleep(tokio::time::Duration::from_secs(5)) => panic!("bundle upload never reached the server"),
    }
    pending.abort();
    assert!(matches!(pending.await, Err(error) if error.is_cancelled()));
    tokio::time::timeout(tokio::time::Duration::from_secs(5), cleaned.notified())
        .await
        .unwrap();
    hold.resume.notify_one();
    assert_abandoned(&fixture);
}

fn assert_abandoned(fixture: &Fixture) {
    fixture.runtime(|state| {
        assert_eq!(state.actions, ["bootstrap", "abandon"]);
        assert_eq!(state.active_attempts(), 0);
    });
}
