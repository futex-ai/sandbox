//! Parallel Boat access and deadline writes after caller cancellation.

use std::{sync::LazyLock, time::Duration};

use chrono::{DateTime, TimeDelta, Utc};
use futures_util::StreamExt;
use sandbox_interface::{
    ProcessEventStream, ProcessStreamEvent, ProcessStreamOutcome, SandboxFiles, SandboxProcesses,
};
use serde_json::{Value, json};
use tokio::time;

use super::{
    access_gate_budget_tests::park_reply,
    access_gate_reservation_tests::{archive_after, idle_fixture},
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    runtime_file_tests::read,
    runtime_tests::request,
    support::{
        fixture::Fixture,
        resumable_fixture::with_virtual_time_and_idle_timeout,
        state::{CAPTURE_SOURCE, sandbox},
        wire::Reply,
    },
};

const IDLE_SECONDS: u32 = 20;

#[tokio::test]
async fn one_shot_access_finishes_while_an_opening_read_waits() {
    second_stream_finishes_while_first_read_is_parked(
        sandbox(
            CAPTURE_SOURCE,
            json!({"sandbox.lifetime":"one_shot","sandbox.ttl":"21600"}),
            false,
        ),
        &["GET", "GET"],
    )
    .await;
}

#[tokio::test]
async fn resumable_access_finishes_while_an_opening_read_waits() {
    second_stream_finishes_while_first_read_is_parked(idle_sandbox(), &["GET", "GET", "PATCH"])
        .await;
}

async fn second_stream_finishes_while_first_read_is_parked(row: Value, expected: &[&str]) {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, row.clone());
    let (read_started, _release_read) = park_reply(
        &fixture,
        "GET",
        &sandbox_path(),
        Reply::json(200, json!({"ok":true,"type":"sandbox.info","sandbox":row})),
    );
    let first = fixture.backend.read_file(read(16, 0));
    tokio::pin!(first);
    tokio::select! {
        () = read_started.notified() => {}
        _ = &mut first => panic!("the first call returned before its opening read was parked"),
    }

    time::pause();
    let second = with_virtual_time_and_idle_timeout(&fixture, IDLE_SECONDS);
    let mut stream_request = request();
    stream_request.deadline = Duration::from_secs(12);
    stream_request.idle_timeout = Duration::from_secs(6);
    let stream = second.stream_process(stream_request).await.unwrap();
    time::resume();

    assert_stream_completes(stream).await;
    assert_eq!(sandbox_methods(&fixture), expected);
}

#[tokio::test]
async fn cancelled_access_keeps_its_write_order_until_the_boat_reply() {
    let fixture = idle_fixture(IDLE_SECONDS).await;
    fixture.state.lock().unwrap().deadline_clock = provider_time;
    let mut first_update = idle_sandbox();
    first_update["ttlSeconds"] = json!(20);
    first_update["archiveAfter"] = json!(provider_time() + TimeDelta::seconds(20));
    let (write_started, release_write) = park_reply(
        &fixture,
        "PATCH",
        &sandbox_path(),
        Reply::json(
            200,
            json!({"ok":true,"type":"sandbox.updated","sandbox":first_update}),
        ),
    );
    {
        let first = fixture.backend.read_file(read(16, 0));
        tokio::pin!(first);
        tokio::select! {
            () = write_started.notified() => {}
            _ = &mut first => panic!("the first call returned before its PATCH reply was parked"),
        }
    }

    time::pause();
    let second = with_virtual_time_and_idle_timeout(&fixture, IDLE_SECONDS);
    let mut stream_request = request();
    stream_request.deadline = Duration::from_secs(120);
    let second_access = second.stream_process(stream_request);
    tokio::pin!(second_access);
    let waiting = time::timeout(Duration::from_secs(1), second_access.as_mut()).await;
    assert_eq!(
        sandbox_methods(&fixture),
        ["GET", "PATCH", "GET"],
        "the second access must read Boat state without dispatching its PATCH before the first reply"
    );
    assert!(
        waiting.is_err(),
        "the second access must wait for the first reply"
    );

    time::resume();
    put_sandbox(&fixture, first_update);
    release_write.notify_one();
    let stream = second_access.await.unwrap();
    assert_stream_completes(stream).await;

    assert_eq!(
        sandbox_methods(&fixture),
        ["GET", "PATCH", "GET", "GET", "PATCH"]
    );
    let calls = fixture.captured();
    assert_eq!(calls[1].body, json!({"ttlSeconds":20}));
    assert_eq!(calls[4].body, json!({"ttlSeconds":120}));
    assert_eq!(
        archive_after(&fixture),
        provider_time() + TimeDelta::seconds(120)
    );
}

async fn assert_stream_completes(mut stream: ProcessEventStream) {
    assert_eq!(
        stream.next().await,
        Some(ProcessStreamEvent::Started { pid: 2001 }),
        "the second stream must start while its budget remains"
    );
    let remaining = stream.collect::<Vec<_>>().await;
    assert_eq!(
        remaining.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::Completed
        ))
    );
}

fn provider_time() -> DateTime<Utc> {
    static NOW: LazyLock<DateTime<Utc>> = LazyLock::new(Utc::now);
    *NOW
}

fn sandbox_methods(fixture: &Fixture) -> Vec<String> {
    let path = sandbox_path();
    fixture
        .captured()
        .into_iter()
        .filter(|call| call.path == path)
        .map(|call| call.method)
        .collect()
}
