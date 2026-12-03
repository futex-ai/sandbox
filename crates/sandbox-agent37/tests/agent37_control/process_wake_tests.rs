//! Supervisor cleanup and process outcomes after a refused exec.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_interface::{
    ProcessStreamEvent, ProcessStreamOutcome, SandboxLifecycle, SandboxLifetime, SandboxProcesses,
};
use tokio::time::advance;

use super::{
    exec_wake_tests::refusal,
    support::{Action, Fault, Fixture, create_request, manual_time, stream_request},
};

#[tokio::test]
async fn process_deletion_during_wake_check_reports_transport_failure() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture.server.runtime_fault(
        Action::Poll,
        Fault::Status("deleting", refusal(400, "invalid_request")),
    );
    let events: Vec<_> = fixture
        .backend
        .stream_process(stream_request(&reference))
        .await
        .unwrap()
        .collect()
        .await;
    assert_eq!(
        events,
        [ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::TransportFailure
        )]
    );
}

#[tokio::test]
async fn process_cleanup_blocked_by_wake_refusal_keeps_supervisor_slot() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture
            .backend
            .create_sandbox(create_request(SandboxLifetime::OneShot {
                max_lifetime: Duration::from_secs(180),
            }))
            .await
            .unwrap()
            .provider_ref;
        for _ in 0..8 {
            fixture.server.status(reference.as_str(), "running");
            fixture.server.runtime_fault(
                Action::Poll,
                Fault::Status("sleeping", refusal(503, "wake_failed")),
            );
            let mut request = stream_request(&reference);
            request.deadline = Duration::from_secs(12);
            let events: Vec<_> = fixture
                .backend
                .stream_process(request)
                .await
                .unwrap()
                .collect()
                .await;
            assert_eq!(
                events,
                [ProcessStreamEvent::Outcome(
                    ProcessStreamOutcome::TransportFailure
                )]
            );
        }
        assert_eq!(launched(&fixture), 8);
        assert!(!fixture.server.runtime_calls().contains(&Action::Abandon));

        fixture.server.status(reference.as_str(), "running");
        let mut request = stream_request(&reference);
        request.idle_timeout = Duration::from_secs(30);
        let events = fixture.backend.stream_process(request).await.unwrap();
        let clock = async {
            for _ in 0..14 {
                fixture
                    .backend
                    .inspect_sandbox(reference.clone())
                    .await
                    .unwrap();
                advance(Duration::from_secs(1)).await;
                assert_eq!(launched(&fixture), 8);
            }
            advance(Duration::from_secs(2)).await;
            fixture.server.wait_action(Action::Launch, 9).await;
        };
        let (events, ()) = tokio::join!(events.collect::<Vec<_>>(), clock);
        assert_eq!(
            events.last(),
            Some(&ProcessStreamEvent::Outcome(
                ProcessStreamOutcome::Completed
            ))
        );
    })
    .await;
}

fn launched(fixture: &Fixture) -> usize {
    fixture
        .server
        .runtime_calls()
        .iter()
        .filter(|&&action| action == Action::Launch)
        .count()
}
