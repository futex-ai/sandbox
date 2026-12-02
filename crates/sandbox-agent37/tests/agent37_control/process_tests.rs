//! Shared process probes and framed completion over the local exec route.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_interface::{
    Error, ProcessStreamEvent, ProcessStreamOutcome, SandboxProcesses,
    conformance::exercise_processes,
};

use super::support::{Action, Fixture, Frame, PollStatus, PollStep, run_request, stream_request};

#[tokio::test]
async fn shared_probe_preserves_collected_and_streaming_context() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    exercise_processes(&fixture.backend, reference)
        .await
        .unwrap();
    let actions = fixture.server.runtime_actions();
    for action in [
        Action::Launch,
        Action::Release,
        Action::Ack,
        Action::Abandon,
    ] {
        assert_eq!(
            actions.iter().filter(|&&actual| actual == action).count(),
            2
        );
    }
    assert!(!actions.contains(&Action::Terminate));
}

#[tokio::test]
async fn malformed_batches_kill_only_the_valid_unfinished_prefix() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (frames, offset, kill, started, exited) in [
        (vec![Frame::Start(0)], false, false, false, false),
        (
            vec![
                Frame::Start(12),
                Frame::Raw(b"invalid\n".to_vec()),
                Frame::Exit(0, true),
            ],
            false,
            true,
            true,
            false,
        ),
        (
            vec![Frame::Start(12), Frame::Exit(0, true)],
            false,
            false,
            true,
            true,
        ),
        (
            vec![
                Frame::Start(12),
                Frame::Exit(0, true),
                Frame::Success,
                Frame::Raw(b"x".to_vec()),
            ],
            false,
            false,
            true,
            true,
        ),
        (
            vec![Frame::Start(12), Frame::Exit(0, true), Frame::Success],
            true,
            false,
            false,
            false,
        ),
    ] {
        let before = fixture.server.runtime_actions().len();
        let mut step = PollStep::running(frames);
        step.status = PollStatus::Ended;
        step.incorrect_offset = offset;
        fixture.server.fixed_polls(vec![step]);
        let events: Vec<_> = fixture
            .backend
            .stream_process(stream_request(&reference))
            .await
            .unwrap()
            .collect()
            .await;
        let mut expected = Vec::new();
        if started {
            expected.push(ProcessStreamEvent::Started { pid: 12 });
        }
        if exited {
            expected.push(ProcessStreamEvent::Exited {
                exit_code: 0,
                exited: true,
            });
        }
        expected.push(ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::TransportFailure,
        ));
        assert_eq!(events, expected);
        assert_eq!(
            fixture.server.runtime_actions()[before..].contains(&Action::Terminate),
            kill
        );
    }
}

#[tokio::test]
async fn success_marker_followed_by_failed_supervisor_is_transport_failure() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let mut failed = PollStep::running(Vec::new());
    failed.status = PollStatus::Failed;
    fixture.server.fixed_polls(vec![
        PollStep::running(vec![
            Frame::Start(123),
            Frame::Exit(9, false),
            Frame::Success,
        ]),
        failed,
    ]);
    let result = fixture.backend.run_process(run_request(&reference)).await;
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    let calls = fixture.server.runtime_actions();
    assert!(calls.contains(&Action::Ack));
    assert!(!calls.contains(&Action::Terminate));
}

#[tokio::test]
async fn preserves_distinct_overflow_prefixes_and_terminates_unfinished_group() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (frame, expected) in [
        (
            Frame::Stdout(b"12345".to_vec()),
            ProcessStreamOutcome::StdoutOverflow,
        ),
        (
            Frame::Stderr(b"12345".to_vec()),
            ProcessStreamOutcome::StderrOverflow,
        ),
    ] {
        let before = fixture.server.runtime_actions().len();
        fixture
            .server
            .fixed_polls(vec![PollStep::running(vec![Frame::Start(123), frame])]);
        let mut request = stream_request(&reference);
        request.stdout_limit = 3;
        request.stderr_limit = 3;
        let events: Vec<_> = fixture
            .backend
            .stream_process(request)
            .await
            .unwrap()
            .collect()
            .await;
        let prefix = if expected == ProcessStreamOutcome::StdoutOverflow {
            ProcessStreamEvent::Stdout(b"123".to_vec())
        } else {
            ProcessStreamEvent::Stderr(b"123".to_vec())
        };
        assert_eq!(
            events,
            [
                ProcessStreamEvent::Started { pid: 123 },
                prefix,
                ProcessStreamEvent::Outcome(expected)
            ]
        );
        let actions = fixture.server.runtime_actions();
        assert!(actions[before..].ends_with(&[Action::Terminate, Action::Abandon]));
    }
}

#[tokio::test]
async fn backpressure_ends_without_waiting_for_consumer_or_killing_decoded_exit() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for exited in [false, true] {
        let mut frames = vec![Frame::Stdout(vec![0]); 65];
        if exited {
            frames.push(Frame::Exit(0, true));
            frames.push(Frame::Success);
        }
        fixture.server.fixed_polls(vec![
            PollStep::running(vec![Frame::Start(123)]),
            PollStep::running(frames),
        ]);
        let mut events = fixture
            .backend
            .stream_process(stream_request(&reference))
            .await
            .unwrap();
        assert_eq!(
            events.next().await,
            Some(ProcessStreamEvent::Started { pid: 123 })
        );
        let cleanup = if exited {
            Action::Ack
        } else {
            Action::Terminate
        };
        tokio::time::timeout(
            Duration::from_secs(15),
            fixture.server.wait_action(cleanup, 1),
        )
        .await
        .unwrap();
        let events: Vec<_> = events.collect().await;
        assert_eq!(
            events,
            [
                vec![ProcessStreamEvent::Stdout(vec![0]); 32],
                vec![ProcessStreamEvent::Outcome(
                    ProcessStreamOutcome::ConsumerBackpressure
                )],
            ]
            .concat()
        );
        let actions = fixture.server.runtime_actions();
        assert_eq!(
            actions
                .iter()
                .filter(|&&action| action == Action::Terminate)
                .count(),
            1
        );
    }
}
