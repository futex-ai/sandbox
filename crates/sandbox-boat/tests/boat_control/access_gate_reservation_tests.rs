//! Deadline reservations across Boat runtime and lifecycle calls.

use std::{sync::Arc, time::Duration};

use chrono::{DateTime, TimeDelta, Utc};
use futures_util::StreamExt;
use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::{
    ProcessEventStream, ProcessStreamEvent, ProcessStreamOutcome, ProviderRef, SandboxFiles,
    SandboxProcesses, SandboxResumableLifecycle, SandboxState, SandboxTerminals,
};
use serde_json::json;
use tokio::{sync::Notify, time};

use super::{
    access_gate_budget_tests::park_reply,
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    runtime_file_tests::read,
    runtime_tests::request,
    support::{
        fixture::Fixture,
        state::{CAPTURE_SOURCE, Override},
        wire::Reply,
    },
};

#[tokio::test]
async fn file_access_keeps_an_active_stream_deadline() {
    let fixture = idle_fixture(20).await;
    let (stream, finish) = start_stream(&fixture).await;
    let reserved = archive_after(&fixture);

    let before = fixture.captured().len();
    read_file(&fixture).await;
    assert_refresh(&fixture, before, "PATCH", &sandbox_path());
    assert!(
        archive_after(&fixture) >= reserved,
        "file access shortened the active stream reservation"
    );

    finish_stream(stream, finish).await;
}

#[tokio::test]
async fn running_resume_keeps_an_active_stream_deadline_when_boat_omits_it() {
    let fixture = idle_fixture(20).await;
    let (stream, finish) = start_stream(&fixture).await;
    let reserved = archive_after(&fixture);
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "GET".to_owned(),
        path: sandbox_path(),
        reply: Reply::json(
            200,
            json!({"ok":true,"type":"sandbox.info","sandbox":idle_sandbox()}),
        ),
    });

    let before = fixture.captured().len();
    let id = ProviderRef::new(CAPTURE_SOURCE);
    let resumed = fixture.backend.resume_sandbox(id.clone()).await.unwrap();
    assert_eq!(resumed.provider_ref, id);
    assert_eq!(resumed.state, SandboxState::Ready);
    assert_refresh(
        &fixture,
        before,
        "POST",
        &format!("{}/resume", sandbox_path()),
    );
    let body = &fixture.captured()[before + 1].body;
    assert_eq!(body["noEnv"], true);
    assert!(
        archive_after(&fixture) >= reserved,
        "running resume shortened the active stream reservation: {body}"
    );

    finish_stream(stream, finish).await;
}

#[tokio::test]
async fn file_access_keeps_a_later_deadline_reported_by_boat() {
    let fixture = idle_fixture(20).await;
    let reserved = Utc::now() + TimeDelta::seconds(600);
    let mut row = idle_sandbox();
    row["archiveAfter"] = json!(reserved);
    put_sandbox(&fixture, row);

    read_file(&fixture).await;
    assert_refresh(&fixture, 0, "PATCH", &sandbox_path());
    assert!(
        archive_after(&fixture) >= reserved,
        "file access shortened the deadline reported by Boat"
    );
}

#[tokio::test]
async fn resume_after_a_stop_drops_the_reservation_of_an_ended_stream() {
    let fixture = idle_fixture(20).await;
    let (stream, finish) = start_stream(&fixture).await;
    finish_stream(stream, finish).await;
    let mut row = idle_sandbox();
    row["state"] = json!("archived");
    row["stop"] = json!({"status":"completed","forced":false});
    put_sandbox(&fixture, row);

    let id = ProviderRef::new(CAPTURE_SOURCE);
    let resumed = fixture.backend.resume_sandbox(id).await.unwrap();
    assert_eq!(resumed.state, SandboxState::Ready);
    let before = fixture.captured().len();
    read_file(&fixture).await;
    assert_refresh(&fixture, before, "PATCH", &sandbox_path());
    assert_eq!(
        fixture.captured()[before + 1].body,
        json!({"ttlSeconds":20}),
        "a stop ended the stream, so its reservation must not outlive the resume"
    );
}

#[tokio::test]
async fn restored_terminal_cleanup_reserves_its_remaining_budget() {
    let fixture = idle_fixture(1).await;
    let reply = Reply::json(
        200,
        json!({"ok":true,"type":"sandbox.info","sandbox":idle_sandbox()}),
    );
    let (read_started, finish_read) = park_reply(&fixture, "GET", &sandbox_path(), reply);
    time::pause();
    let clock = tokio::spawn(async {
        loop {
            tokio::task::yield_now().await;
        }
    });
    let cleanup = fixture
        .backend
        .clean_restored_terminals(ProviderRef::new(CAPTURE_SOURCE));
    tokio::pin!(cleanup);
    tokio::select! {
        () = read_started.notified() => {}
        result = &mut cleanup => panic!("cleanup returned before the gate read: {result:?}"),
    }
    time::advance(Duration::from_millis(7_250)).await;
    finish_read.notify_one();
    let result = cleanup.await;
    clock.abort();
    result.unwrap();

    assert_refresh(&fixture, 0, "PATCH", &sandbox_path());
    let captured = fixture.captured();
    assert_eq!(
        captured[1].body,
        json!({"ttlSeconds":293}),
        "restored cleanup must reserve the ceiling of its remaining 292.75 seconds"
    );
    assert!(captured.iter().any(|entry| {
        entry.body["command"]
            .as_str()
            .is_some_and(|command| command.ends_with(" terminal-restore-cleanup"))
    }));
}

pub(super) async fn idle_fixture(idle_seconds: u32) -> Fixture {
    let conventions = BoatRuntimeConventions::default()
        .with_idle_timeout_seconds(idle_seconds)
        .unwrap();
    let fixture = Fixture::start_with_conventions(conventions).await;
    put_sandbox(&fixture, idle_sandbox());
    fixture
        .state
        .lock()
        .unwrap()
        .runtime
        .files
        .insert("/workspace/file".to_owned(), b"file contents".to_vec());
    fixture
}

async fn start_stream(fixture: &Fixture) -> (ProcessEventStream, Arc<Notify>) {
    let finish = Arc::new(Notify::new());
    fixture.state.lock().unwrap().runtime.finish = Some(finish.clone());
    let mut request = request();
    request.deadline = Duration::from_secs(120);
    let mut stream = fixture.backend.stream_process(request).await.unwrap();
    assert_eq!(
        stream.next().await,
        Some(ProcessStreamEvent::Started { pid: 2001 })
    );
    assert_refresh(fixture, 0, "PATCH", &sandbox_path());
    assert_eq!(fixture.captured()[1].body, json!({"ttlSeconds":120}));
    (stream, finish)
}

async fn finish_stream(stream: ProcessEventStream, finish: Arc<Notify>) {
    finish.notify_one();
    let events = stream.collect::<Vec<_>>().await;
    assert_eq!(
        events.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::Completed
        ))
    );
}

pub(super) async fn read_file(fixture: &Fixture) {
    assert_eq!(
        fixture.backend.read_file(read(16, 0)).await.unwrap().bytes,
        b"file contents"
    );
}

pub(super) fn archive_after(fixture: &Fixture) -> DateTime<Utc> {
    let state = fixture.state.lock().unwrap();
    serde_json::from_value(state.sandboxes[CAPTURE_SOURCE]["archiveAfter"].clone()).unwrap()
}

pub(super) fn assert_refresh(fixture: &Fixture, before: usize, method: &str, path: &str) {
    let calls = fixture.captured();
    assert_eq!(calls[before].method, "GET");
    assert_eq!(calls[before].path, sandbox_path());
    assert_eq!(calls[before + 1].method, method);
    assert_eq!(calls[before + 1].path, path);
}
