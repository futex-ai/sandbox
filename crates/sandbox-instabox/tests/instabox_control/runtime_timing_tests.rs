//! Absolute and idle budgets over a real TLS stream with a virtual clock.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome, SandboxProcesses};
use tokio::task::JoinHandle;

use super::{
    runtime_process_tests::request,
    support::{fixture::Fixture, runtime_frames::WORKLOAD_PID, runtime_state::Fault},
};

struct ManualClock(JoinHandle<()>);

impl ManualClock {
    fn pause() -> Self {
        tokio::time::pause();
        Self(tokio::spawn(async {
            loop {
                tokio::task::yield_now().await;
            }
        }))
    }
}

impl Drop for ManualClock {
    fn drop(&mut self) {
        self.0.abort();
        tokio::time::resume();
    }
}

#[tokio::test]
async fn silence_before_start_expires_the_idle_timer() {
    let fixture = Fixture::start().await;
    let opened = fixture.runtime(|runtime| {
        runtime.fault = Fault::Silent;
        runtime.opened.clone()
    });
    let mut request = request();
    request.idle_timeout = Duration::from_secs(10);
    let stream = fixture.backend().stream_process(request).await.unwrap();
    let pending = tokio::spawn(stream.collect::<Vec<_>>());
    opened.notified().await;
    let clock = ManualClock::pause();
    assert!(!pending.is_finished());
    tokio::time::advance(Duration::from_secs(10)).await;
    drop(clock);
    assert_eq!(
        pending.await.unwrap(),
        [ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::IdleTimeout
        )]
    );
    assert!(!fixture.runtime(|runtime| runtime.actions.contains(&"release")));
}

#[tokio::test]
async fn sse_ping_after_release_does_not_postpone_the_idle_timeout() {
    let fixture = Fixture::start().await;
    let (released, ping, ping_sent, terminated) = fixture.runtime(|runtime| {
        runtime.fault = Fault::Pings;
        (
            runtime.released.clone(),
            runtime.ping.clone(),
            runtime.ping_sent.clone(),
            runtime.terminated.clone(),
        )
    });
    let mut request = request();
    request.idle_timeout = Duration::from_secs(10);
    let stream = fixture.backend().stream_process(request).await.unwrap();
    let pending = tokio::spawn(stream.collect::<Vec<_>>());
    released.notified().await;
    let clock = ManualClock::pause();
    tokio::time::advance(Duration::from_secs(6)).await;
    ping.notify_one();
    ping_sent.notified().await;
    assert!(!pending.is_finished());
    tokio::time::advance(Duration::from_secs(4)).await;
    terminated.notified().await;
    drop(clock);
    assert_eq!(
        pending.await.unwrap(),
        [ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::IdleTimeout
        )]
    );
}

#[tokio::test]
async fn absolute_deadline_expires_with_a_started_workload() {
    let fixture = Fixture::start().await;
    fixture.runtime(|runtime| runtime.fault = Fault::HoldAfterPid);
    let mut request = request();
    request.deadline = Duration::from_secs(10);
    request.idle_timeout = request.deadline;
    let mut stream = fixture.backend().stream_process(request).await.unwrap();
    assert_eq!(
        stream.next().await,
        Some(ProcessStreamEvent::Started { pid: WORKLOAD_PID })
    );
    let clock = ManualClock::pause();
    tokio::time::advance(Duration::from_secs(10)).await;
    drop(clock);
    assert_eq!(
        stream.collect::<Vec<_>>().await.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::DeadlineExpired
        ))
    );
    assert!(fixture.runtime(|runtime| runtime.actions.contains(&"terminate")));
}

#[tokio::test]
async fn absolute_expiry_after_child_exit_requires_transport_eof_for_completion() {
    let fixture = Fixture::start().await;
    let ended = fixture.runtime(|runtime| {
        runtime.fault = Fault::HoldAfterExit;
        runtime.ended.clone()
    });
    let mut request = request();
    request.deadline = Duration::from_secs(10);
    request.idle_timeout = request.deadline;
    let stream = fixture.backend().stream_process(request).await.unwrap();
    let pending = tokio::spawn(stream.collect::<Vec<_>>());
    ended.notified().await;
    let clock = ManualClock::pause();
    tokio::time::advance(Duration::from_secs(10)).await;
    drop(clock);
    assert_eq!(
        pending.await.unwrap().last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::TransportFailure
        ))
    );
    assert!(!fixture.runtime(|runtime| runtime.actions.contains(&"terminate")));
}
