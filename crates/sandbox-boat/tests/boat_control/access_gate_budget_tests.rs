//! Fake-clock coverage of the Boat stream deadline through runtime access.

use std::{sync::Arc, time::Duration};

use futures_util::{FutureExt, StreamExt};
use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome, SandboxProcesses};
use serde_json::json;
use tokio::{
    sync::{Notify, oneshot},
    time,
};

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    runtime_tests::request,
    support::{
        fixture::Fixture,
        state::{CAPTURE_SOURCE, Override, sandbox},
        wire::{Reply, Segment},
    },
};

#[tokio::test]
async fn stream_deadline_includes_the_control_read_and_ttl_update() {
    deadline_after_read("PATCH", &sandbox_path(), idle_sandbox()).await;
}

#[tokio::test]
async fn preparation_uses_the_stream_budget_left_by_the_gate() {
    deadline_after_read(
        "POST",
        &format!("{}/commands", sandbox_path()),
        sandbox(CAPTURE_SOURCE, json!({}), false),
    )
    .await;
}

async fn deadline_after_read(method: &str, path: &str, row: serde_json::Value) {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, row.clone());
    let (read_started, finish_read) = park_reply(
        &fixture,
        "GET",
        &sandbox_path(),
        Reply::json(200, json!({"ok":true,"type":"sandbox.info","sandbox":row})),
    );
    let (next_started, _finish_next) =
        park_reply(&fixture, method, path, Reply::json(200, json!({})));
    let mut request = request();
    request.deadline = Duration::from_secs(8);
    request.idle_timeout = Duration::from_secs(4);

    time::pause();
    let (stop, mut running) = oneshot::channel::<()>();
    let keeper = tokio::spawn(async move {
        // Keep virtual time fixed while the local sockets negotiate TLS.
        loop {
            tokio::select! { _ = &mut running => break, _ = tokio::task::yield_now() => {} }
        }
    });
    let operation = fixture.backend.stream_process(request);
    tokio::pin!(operation);
    let first_is_read = tokio::select! {
        () = read_started.notified() => true,
        () = next_started.notified() => false,
        _ = &mut operation => false,
    };
    assert!(
        first_is_read,
        "the stream must read Boat state before {method} {path}"
    );
    time::advance(Duration::from_secs(5)).await;
    finish_read.notify_one();
    let reached_next = tokio::select! {
        () = next_started.notified() => true,
        _ = &mut operation => false,
    };
    assert!(reached_next, "the gate must advance to {method} {path}");
    let requests = fixture.captured();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, sandbox_path());
    assert_eq!(requests[1].method, method);
    assert_eq!(requests[1].path, path);

    time::advance(Duration::from_secs(2)).await;
    assert!(operation.as_mut().now_or_never().is_none());
    time::advance(Duration::from_secs(1)).await;
    stop.send(()).unwrap();
    keeper.await.unwrap();
    let events = time::timeout(Duration::from_millis(20), operation)
        .await
        .expect("the original stream deadline must expire")
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events,
        [ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::DeadlineExpired
        )]
    );
    assert!(
        fixture
            .captured()
            .iter()
            .all(|request| request.body["detached"] != true)
    );
}

pub(super) fn park_reply(
    fixture: &Fixture,
    method: &str,
    path: &str,
    mut reply: Reply,
) -> (Arc<Notify>, Arc<Notify>) {
    let started = Arc::new(Notify::new());
    let finish = Arc::new(Notify::new());
    reply.segments = vec![
        Segment {
            bytes: Vec::new(),
            wait: None,
            sent: Some(started.clone()),
        },
        Segment {
            bytes: Vec::new(),
            wait: Some(finish.clone()),
            sent: None,
        },
    ];
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: method.to_owned(),
        path: path.to_owned(),
        reply,
    });
    (started, finish)
}
