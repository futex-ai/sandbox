//! Stream corruption, output bounds, and cleanup ownership over HTTPS.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_interface::{Error, ProcessStreamEvent, ProcessStreamOutcome, SandboxProcesses};

use super::{
    runtime_process_tests::request,
    support::{fixture::Fixture, runtime_frames::WORKLOAD_PID, runtime_state::Fault},
};

async fn failure(fault: Fault, killed: bool) {
    let fixture = Fixture::start().await;
    fixture.runtime(|runtime| runtime.fault = fault);
    let events = fixture
        .backend()
        .stream_process(request())
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::TransportFailure
        ))
    );
    assert_eq!(
        fixture.runtime(|runtime| runtime.actions.contains(&"terminate")),
        killed
    );
}

#[tokio::test]
async fn reconnect_keeps_partial_child_frames_and_resumes_from_the_exact_offset() {
    let fixture = Fixture::start().await;
    fixture.runtime(|runtime| runtime.fault = Fault::Reconnect);
    let mut request = request();
    request.deadline = Duration::from_secs(3_600);
    let events = fixture
        .backend()
        .stream_process(request)
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events,
        [
            ProcessStreamEvent::Started { pid: WORKLOAD_PID },
            ProcessStreamEvent::Stdout(b"stdout".to_vec()),
            ProcessStreamEvent::Stderr(b"stderr".to_vec()),
            ProcessStreamEvent::Exited {
                exit_code: 0,
                exited: true
            },
            ProcessStreamEvent::Outcome(ProcessStreamOutcome::Completed),
        ]
    );
    let offsets = fixture.runtime(|runtime| runtime.offsets.clone());
    assert!(matches!(offsets.as_slice(), [0, next] if *next > 0));
    let capture = fixture.captured();
    let attaches = capture
        .iter()
        .filter(|row| {
            row.headers
                .get("accept")
                .is_some_and(|value| value == "text/event-stream")
        })
        .collect::<Vec<_>>();
    assert_eq!(attaches.len(), 2);
    assert!(attaches.iter().all(|row| row.body["timeoutSeconds"] == 600));
    assert!(
        attaches[0].body["cmd"]
            .as_str()
            .unwrap()
            .ends_with(" attach '0:540000'")
    );
    assert!(
        attaches[1].body["cmd"]
            .as_str()
            .unwrap()
            .ends_with(&format!(" attach '{}:540000'", offsets[1]))
    );
}

#[tokio::test]
async fn wrong_attempt_and_offset_gap_fail_before_parsing_workload_events() {
    failure(Fault::WrongAttempt, true).await;
    failure(Fault::OffsetGap, true).await;
}

#[tokio::test]
async fn a_malformed_frame_cannot_hide_a_live_child_behind_a_later_exit() {
    failure(Fault::MalformedThenEnd, true).await;
}

#[tokio::test]
async fn partial_frame_at_eof_and_lost_supervisor_fail_the_attachment() {
    failure(Fault::Partial, true).await;
    failure(Fault::Lost, true).await;
}

#[tokio::test]
async fn missing_success_and_nonzero_attach_exit_fail_even_after_child_exit() {
    failure(Fault::MissingSuccess, false).await;
    failure(Fault::AttachExit, false).await;
}

#[tokio::test]
async fn sse_error_stderr_and_bytes_after_exit_fail_the_transport() {
    failure(Fault::Error, true).await;
    failure(Fault::Stderr, true).await;
    failure(Fault::AfterExit, false).await;
}

#[tokio::test]
async fn stdout_and_stderr_overflow_yield_only_their_bounded_prefix_before_the_outcome() {
    let fixture = Fixture::start().await;
    let mut stdout = request();
    stdout.stdout_limit = 3;
    let events = fixture
        .backend()
        .stream_process(stdout)
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events,
        [
            ProcessStreamEvent::Started { pid: WORKLOAD_PID },
            ProcessStreamEvent::Stdout(b"std".to_vec()),
            ProcessStreamEvent::Outcome(ProcessStreamOutcome::StdoutOverflow),
        ]
    );
    let mut stderr = request();
    stderr.stderr_limit = 3;
    let events = fixture
        .backend()
        .stream_process(stderr)
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events,
        [
            ProcessStreamEvent::Started { pid: WORKLOAD_PID },
            ProcessStreamEvent::Stdout(b"stdout".to_vec()),
            ProcessStreamEvent::Stderr(b"std".to_vec()),
            ProcessStreamEvent::Outcome(ProcessStreamOutcome::StderrOverflow),
        ]
    );
    assert!(!fixture.runtime(|runtime| runtime.actions.contains(&"terminate")));
}

#[tokio::test]
async fn staging_overflow_terminates_without_consumer_capacity() {
    let fixture = Fixture::start().await;
    let terminated = fixture.runtime(|runtime| {
        runtime.fault = Fault::Backpressure;
        runtime.terminated.clone()
    });
    let mut stream = fixture.backend().stream_process(request()).await.unwrap();
    assert_eq!(
        stream.next().await,
        Some(ProcessStreamEvent::Started { pid: WORKLOAD_PID })
    );
    tokio::time::timeout(Duration::from_secs(20), terminated.notified())
        .await
        .unwrap();
    let events = stream.collect::<Vec<_>>().await;
    assert_eq!(
        events.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::ConsumerBackpressure
        ))
    );
}

#[tokio::test]
async fn drop_before_lazy_launch_removes_prepared_state_without_starting_a_supervisor() {
    let fixture = Fixture::start().await;
    let cleaned = fixture.runtime(|runtime| runtime.cleaned.clone());
    let stream = fixture.backend().stream_process(request()).await.unwrap();
    drop(stream);
    tokio::time::timeout(Duration::from_secs(20), cleaned.notified())
        .await
        .unwrap();
    assert_eq!(
        fixture.runtime(|runtime| runtime.actions.clone()),
        ["bootstrap", "clean"]
    );
}

#[tokio::test]
async fn drop_before_release_terminates_and_cleans_without_releasing() {
    let fixture = Fixture::start().await;
    let (opened, cleaned) = fixture.runtime(|runtime| {
        runtime.fault = Fault::HoldBeforeRelease;
        (runtime.opened.clone(), runtime.cleaned.clone())
    });
    let mut stream = fixture.backend().stream_process(request()).await.unwrap();
    let pending = tokio::spawn(async move { stream.next().await });
    tokio::time::timeout(Duration::from_secs(20), opened.notified())
        .await
        .unwrap();
    pending.abort();
    let _ = pending.await;
    tokio::time::timeout(Duration::from_secs(20), cleaned.notified())
        .await
        .unwrap();
    assert_eq!(
        fixture.runtime(|runtime| runtime.actions.clone()),
        ["bootstrap", "supervise", "attach", "terminate", "clean",]
    );
}

#[tokio::test]
async fn drop_after_the_workload_pid_terminates_the_unfinished_attempt_once() {
    let fixture = Fixture::start().await;
    let cleaned = fixture.runtime(|runtime| {
        runtime.fault = Fault::HoldAfterPid;
        runtime.cleaned.clone()
    });
    let mut stream = fixture.backend().stream_process(request()).await.unwrap();
    assert_eq!(
        stream.next().await,
        Some(ProcessStreamEvent::Started { pid: WORKLOAD_PID })
    );
    drop(stream);
    tokio::time::timeout(Duration::from_secs(20), cleaned.notified())
        .await
        .unwrap();
    assert_eq!(
        fixture.runtime(|runtime| runtime.actions.clone()),
        [
            "bootstrap",
            "supervise",
            "attach",
            "release",
            "terminate",
            "clean",
        ]
    );
}

#[tokio::test]
async fn process_validates_context_before_argv_output_limits_and_timers_and_before_network() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let mut invalid = request();
    invalid.cwd = Some("relative".to_owned());
    invalid.command.clear();
    assert!(matches!(
        backend.stream_process(invalid).await,
        Err(Error::InvalidProcessRunContext { .. })
    ));
    let mut invalid = request();
    invalid.command.clear();
    invalid.stdout_limit = usize::MAX;
    assert!(matches!(
        backend.stream_process(invalid).await,
        Err(Error::EmptyText { .. })
    ));
    let mut invalid = request();
    invalid.stdout_limit = usize::MAX;
    invalid.deadline = Duration::from_secs(3601);
    assert!(matches!(
        backend.stream_process(invalid).await,
        Err(Error::InvalidLength {
            field: "stdout_limit",
            ..
        })
    ));
    let mut invalid = request();
    invalid.deadline = Duration::from_secs(3601);
    invalid.idle_timeout = Duration::ZERO;
    assert!(matches!(
        backend.stream_process(invalid).await,
        Err(Error::InvalidSeconds { maximum: 3600, .. })
    ));
    let mut invalid = request();
    invalid.idle_timeout = Duration::ZERO;
    assert!(matches!(
        backend.stream_process(invalid).await,
        Err(Error::InvalidProcessIdleTimeout)
    ));
    assert!(fixture.captured().is_empty());
}
