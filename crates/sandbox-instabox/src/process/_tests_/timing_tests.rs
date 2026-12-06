//! Process timing and PID observation through the public stream entry point.

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome};
use serde_json::json;
use tokio::{
    sync::Notify,
    time::{advance, timeout},
};

use super::timing_support::{Fixture, ReleaseReply};

#[tokio::test(start_paused = true)]
async fn drop_discovers_a_late_pid_while_the_release_reply_is_held() {
    drop_discovers_started(false).await;
}

#[tokio::test(start_paused = true)]
async fn drop_discovers_a_late_pid_after_the_release_reply_fails() {
    drop_discovers_started(true).await;
}

async fn drop_discovers_started(fail: bool) {
    let release = Arc::new(ReleaseReply {
        resume: Notify::new(),
        replied: Notify::new(),
        fail,
    });
    let mut fixture = Fixture::new(Some(release.clone()));
    let mut events = fixture.stream(1).await;
    let caller = tokio::spawn(async move { events.next().await });
    let feed = fixture.opened().await;
    fixture.released.notified().await;
    caller.abort();
    let _ = caller.await;
    tokio::task::yield_now().await;
    if fail {
        release.resume.notify_one();
        timeout(Duration::from_nanos(1), release.replied.notified())
            .await
            .unwrap();
    }
    advance(Duration::from_secs(2)).await;
    assert!(
        !feed.input.is_closed(),
        "PID discovery must continue after idle and failed release"
    );
    feed.input
        .send(fixture.frame("started", json!({"pid":123})))
        .await
        .unwrap();
    assert!(
        timeout(Duration::from_nanos(1), fixture.cleaned.notified())
            .await
            .is_ok(),
        "late PID must trigger cleanup inside the grace"
    );
    assert_eq!(
        fixture.actions(),
        ["detached", "release", "terminate", "clean"]
    );
}

#[tokio::test(start_paused = true)]
async fn workload_output_resets_idle_while_the_release_reply_is_held() {
    let release = Arc::new(ReleaseReply {
        resume: Notify::new(),
        replied: Notify::new(),
        fail: false,
    });
    let mut fixture = Fixture::new(Some(release));
    let events = fixture.stream(3).await;
    let pending = tokio::spawn(events.collect::<Vec<_>>());
    let feed = fixture.opened().await;
    fixture.released.notified().await;
    advance(Duration::from_secs(2)).await;
    let mut data = fixture.frame("started", json!({"pid":123}));
    data.extend(fixture.frame("stdout", json!({"data":"eA=="})));
    feed.input.send(data).await.unwrap();
    timeout(Duration::from_nanos(1), feed.consumed.notified())
        .await
        .unwrap();
    advance(Duration::from_secs(1)).await;
    assert!(!pending.is_finished());
    advance(Duration::from_secs(2)).await;
    assert_eq!(
        timeout(Duration::from_nanos(1), pending)
            .await
            .unwrap()
            .unwrap(),
        [
            ProcessStreamEvent::Started { pid: 123 },
            ProcessStreamEvent::Stdout(b"x".to_vec()),
            ProcessStreamEvent::Outcome(ProcessStreamOutcome::IdleTimeout),
        ]
    );
    assert_eq!(
        fixture.actions(),
        ["detached", "release", "terminate", "clean"]
    );
}

#[tokio::test(start_paused = true)]
async fn consumed_sse_ping_leaves_the_existing_idle_cutoff() {
    let mut fixture = Fixture::new(None);
    let events = fixture.stream(10).await;
    let pending = tokio::spawn(events.collect::<Vec<_>>());
    let feed = fixture.opened().await;
    fixture.released.notified().await;
    advance(Duration::from_secs(6)).await;
    feed.input.send(b": ping\n\n".to_vec()).await.unwrap();
    assert!(
        timeout(Duration::from_nanos(1), feed.consumed.notified())
            .await
            .is_ok(),
        "reader must consume the ping and continue reading"
    );
    idle_at_the_original_cutoff(&fixture, pending).await;
}

#[tokio::test(start_paused = true)]
async fn reconnect_and_opening_a_new_attach_leave_the_existing_idle_cutoff() {
    let mut fixture = Fixture::new(None);
    let events = fixture.stream(10).await;
    let pending = tokio::spawn(events.collect::<Vec<_>>());
    let first = fixture.opened().await;
    fixture.released.notified().await;
    advance(Duration::from_secs(6)).await;
    first.input.send(fixture.reconnect()).await.unwrap();
    drop(first);
    let _second = timeout(Duration::from_nanos(1), fixture.opened())
        .await
        .unwrap();
    idle_at_the_original_cutoff(&fixture, pending).await;
}

async fn idle_at_the_original_cutoff(
    fixture: &Fixture,
    pending: tokio::task::JoinHandle<Vec<ProcessStreamEvent>>,
) {
    advance(Duration::from_millis(3_999)).await;
    assert!(
        !pending.is_finished(),
        "the stream must remain pending just before the idle cutoff"
    );
    advance(Duration::from_millis(1)).await;
    let events = timeout(Duration::from_nanos(1), pending)
        .await
        .expect("idle deadline must remain unchanged")
        .unwrap();
    assert_eq!(
        events,
        [ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::IdleTimeout
        )]
    );
    assert_eq!(
        fixture.actions(),
        ["detached", "release", "terminate", "clean"]
    );
}
