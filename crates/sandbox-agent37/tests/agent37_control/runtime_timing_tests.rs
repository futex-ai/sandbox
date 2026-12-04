//! Independent time and consumer-drop outcomes over gated HTTPS replies.

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome, SandboxProcesses};
use tokio::{sync::Notify, time::advance};

use super::support::{Action, Fixture, Frame, PollStep, Reply, manual_time, stream_request};

#[tokio::test]
async fn idle_before_start_ignores_connection_and_hello_activity() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        fixture.server.fixed_polls(vec![
            PollStep::running(Vec::new()).gated(Arc::new(Notify::new())),
        ]);
        let mut request = stream_request(&reference);
        request.idle_timeout = Duration::from_secs(2);
        let events = fixture.backend.stream_process(request).await.unwrap();
        let clock = async {
            fixture.server.wait_action(Action::Poll, 2).await;
            advance(Duration::from_millis(2_001)).await;
        };
        let (events, ()) = tokio::join!(events.collect::<Vec<_>>(), clock);
        assert_eq!(
            events,
            [ProcessStreamEvent::Outcome(
                ProcessStreamOutcome::IdleTimeout
            )]
        );
        assert!(
            !fixture
                .server
                .runtime_actions()
                .contains(&Action::Terminate)
        );
    })
    .await;
}

#[tokio::test]
async fn each_fresh_output_poll_resets_idle_but_empty_polls_do_not() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        let fresh = Arc::new(Notify::new());
        let empty = Arc::new(Notify::new());
        fixture.server.fixed_polls(vec![
            PollStep::running(vec![Frame::Start(123)]),
            PollStep::running(vec![Frame::Stdout(b"fresh".to_vec())]).gated(fresh.clone()),
            PollStep::running(Vec::new()).gated(empty.clone()),
        ]);
        let mut request = stream_request(&reference);
        request.idle_timeout = Duration::from_secs(4);
        let events = fixture.backend.stream_process(request).await.unwrap();
        let clock = async {
            fixture.server.wait_action(Action::Poll, 3).await;
            advance(Duration::from_secs(3)).await;
            fresh.notify_one();
            fixture.server.wait_action(Action::Poll, 4).await;
            advance(Duration::from_secs(3)).await;
            empty.notify_one();
            fixture.server.wait_action(Action::Poll, 5).await;
            advance(Duration::from_millis(1_001)).await;
        };
        let (events, ()) = tokio::join!(events.collect::<Vec<_>>(), clock);
        assert_eq!(
            events,
            [
                ProcessStreamEvent::Started { pid: 123 },
                ProcessStreamEvent::Stdout(b"fresh".to_vec()),
                ProcessStreamEvent::Outcome(ProcessStreamOutcome::IdleTimeout),
            ]
        );
        assert!(
            fixture
                .server
                .runtime_actions()
                .ends_with(&[Action::Terminate, Action::Abandon])
        );
    })
    .await;
}

#[tokio::test]
async fn deadline_after_exit_requires_real_transport_eof() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        for exited in [false, true] {
            let mut frames = vec![Frame::Start(123)];
            if exited {
                frames.push(Frame::Exit(0, true));
                frames.push(Frame::Success);
            }
            fixture.server.fixed_polls(vec![
                PollStep::running(frames),
                PollStep::running(Vec::new()).gated(Arc::new(Notify::new())),
            ]);
            let mut request = stream_request(&reference);
            request.deadline = Duration::from_secs(5);
            request.idle_timeout = request.deadline;
            let events = fixture.backend.stream_process(request).await.unwrap();
            let prior = fixture
                .server
                .runtime_calls()
                .into_iter()
                .filter(|&action| action == Action::Poll)
                .count();
            let clock = async {
                fixture.server.wait_action(Action::Poll, prior + 3).await;
                advance(Duration::from_millis(5_001)).await;
            };
            let (events, ()) = tokio::join!(events.collect::<Vec<_>>(), clock);
            let outcome = if exited {
                ProcessStreamOutcome::TransportFailure
            } else {
                ProcessStreamOutcome::DeadlineExpired
            };
            assert_eq!(events.last(), Some(&ProcessStreamEvent::Outcome(outcome)));
            assert_eq!(
                fixture
                    .server
                    .runtime_actions()
                    .iter()
                    .filter(|&&action| action == Action::Terminate)
                    .count(),
                1
            );
        }
    })
    .await;
}

#[tokio::test]
async fn drop_continues_pending_poll_past_idle_to_kill_late_pid() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        let late = Arc::new(Notify::new());
        fixture.server.fixed_polls(vec![
            PollStep::running(vec![Frame::Start(123)]).gated(late.clone()),
        ]);
        let mut request = stream_request(&reference);
        request.idle_timeout = Duration::from_secs(1);
        let mut events = fixture.backend.stream_process(request).await.unwrap();
        let pending = tokio::spawn(async move { events.next().await });
        fixture.server.wait_action(Action::Poll, 2).await;
        pending.abort();
        assert!(pending.await.unwrap_err().is_cancelled());
        tokio::task::yield_now().await;
        advance(Duration::from_secs(2)).await;
        late.notify_one();
        // The grace timer still governs even though the idle timer expired.
        fixture.server.wait_action(Action::Terminate, 1).await;
        fixture.server.wait_action(Action::Abandon, 1).await;
        assert!(
            fixture
                .server
                .runtime_actions()
                .ends_with(&[Action::Terminate, Action::Abandon])
        );
    })
    .await;
}

#[tokio::test]
async fn dropping_an_unpolled_stream_never_opens_the_supervisor() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let events = fixture
        .backend
        .stream_process(stream_request(&reference))
        .await
        .unwrap();
    drop(events);
    tokio::time::timeout(
        Duration::from_secs(15),
        fixture.server.wait_action(Action::Abandon, 1),
    )
    .await
    .unwrap();
    let calls = fixture.server.runtime_calls();
    assert!(!calls.contains(&Action::Launch));
    assert!(!calls.contains(&Action::Terminate));
}

#[tokio::test]
async fn drop_without_pid_releases_poll_at_grace_without_terminate() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        let disconnected = Arc::new(Notify::new());
        let mut step = PollStep::running(vec![Frame::Start(123)]).gated(Arc::new(Notify::new()));
        step.disconnected = Some(disconnected.clone());
        fixture.server.fixed_polls(vec![step]);
        let mut request = stream_request(&reference);
        request.idle_timeout = Duration::from_secs(1);
        let mut events = fixture.backend.stream_process(request).await.unwrap();
        let task = tokio::spawn(async move { events.next().await });
        fixture.server.wait_action(Action::Poll, 2).await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        tokio::task::yield_now().await;

        let closed = disconnected.notified();
        tokio::pin!(closed);
        advance(Duration::from_secs(2)).await;
        assert!(futures_util::poll!(&mut closed).is_pending());
        advance(Duration::from_millis(1_001)).await;
        closed.await;
        assert!(!fixture.server.runtime_calls().contains(&Action::Terminate));
    })
    .await;
}

#[tokio::test]
async fn connection_uses_absolute_budget_before_any_exec() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        fixture.server.reply(Reply::stall(200));
        let mut request = stream_request(&reference);
        request.deadline = Duration::from_secs(5);
        request.idle_timeout = request.deadline;
        let connection = fixture.backend.stream_process(request);
        let clock = async {
            fixture.server.wait_requests(2).await;
            advance(Duration::from_millis(5_001)).await;
        };
        let (events, ()) = tokio::join!(connection, clock);
        assert_eq!(
            events.unwrap().collect::<Vec<_>>().await,
            [ProcessStreamEvent::Outcome(
                ProcessStreamOutcome::DeadlineExpired
            ),]
        );
        assert_eq!(fixture.server.requests().len(), 2);
        assert_eq!(fixture.server.runtime_calls(), []);
    })
    .await;
}
