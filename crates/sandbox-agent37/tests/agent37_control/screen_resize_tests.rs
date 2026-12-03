//! Screen resize results through the framed HTTPS process stream.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_agent37::Agent37SandboxBackend;
use sandbox_interface::{
    BackendResizeScreenStackRequest, Error, ProviderRef, ResourceKind, Result, SandboxScreens,
    ScreenViewportSize,
};
use serde_json::json;
use tokio::{sync::Notify, time::advance};

use super::{
    ingress_tests::assert_unavailable,
    screen_stack_tests::screen_fixture,
    support::{
        ACK, Action, Fault, Fixture, Frame, PollStatus, PollStep, Reply, manual_time, screen_output,
    },
};

#[tokio::test]
async fn screens_resize_uploads_the_cutoff_and_the_process_that_enforces_it() {
    manual_time(async {
        let fixture = screen_fixture().await;
        let reference = fixture.running().await;
        assert_eq!(
            resize(&fixture, &reference, None).await.unwrap(),
            viewport()
        );
        let bundles = fixture.server.uploaded_bundles();
        assert_eq!(bundles.len(), 1);
        let bundle = &bundles[0];
        assert_eq!(
            bundle["resize_cutoff"],
            json!({
                "boot_id": "c0ae97b1-2368-4221-acc8-829be57e4a42",
                "boot_nanoseconds": 15_001_000_000_u64
            })
        );
        let process = STANDARD
            .decode(bundle["sources"]["process"].as_str().unwrap())
            .unwrap();
        assert!(
            process == Agent37SandboxBackend::RESIZE_PROCESS_SOURCE.as_bytes(),
            "resize must upload the process source that checks the cutoff"
        );
    })
    .await;
}

#[tokio::test]
async fn screens_resize_collects_exact_acknowledgment_from_multiple_frames() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    let (first, second) = ACK.split_at(12);
    fixture.server.fixed_polls(vec![
        PollStep::running(vec![Frame::Start(123), Frame::Stdout(first.to_vec())]),
        PollStep::running(vec![
            Frame::Stderr(b"private diagnostic".to_vec()),
            Frame::Stdout(second.to_vec()),
            Frame::Exit(0, true),
            Frame::Success,
        ]),
    ]);
    assert_eq!(
        resize(&fixture, &reference, None).await.unwrap(),
        viewport()
    );
}

#[tokio::test]
async fn screens_resize_returns_proof_while_cleanup_reply_is_held() {
    manual_time(async {
        let fixture = screen_fixture().await;
        let reference = fixture.running().await;
        let start = Arc::new(Notify::new());
        let report = Arc::new(Notify::new());
        let cleanup = Arc::new(Notify::new());
        let mut eof = PollStep::running(Vec::new()).gated(report.clone());
        eof.status = PollStatus::Ended;
        fixture.server.fixed_polls(vec![
            PollStep::running(vec![Frame::Start(123)]).gated(start.clone()),
            PollStep::running(vec![
                Frame::Stdout(ACK.to_vec()),
                Frame::Exit(0, true),
                Frame::Success,
            ]),
            eof,
        ]);
        let abandoned = Reply::json(
            200,
            json!({"exit_code": 0, "stdout": "", "stderr": "", "truncated": false}),
        )
        .after(Some(cleanup.clone()));
        fixture
            .server
            .runtime_fault(Action::Abandon, Fault::After(abandoned));
        let clock = async {
            fixture.server.wait_action(Action::Poll, 2).await;
            advance(Duration::from_secs(16)).await;
            start.notify_one();
            fixture.server.wait_action(Action::Poll, 4).await;
            advance(Duration::from_secs(18)).await;
            report.notify_one();
            fixture.server.wait_action(Action::Abandon, 1).await;
            advance(Duration::from_millis(1_001)).await;
        };
        let (result, ()) = tokio::join!(resize(&fixture, &reference, None), clock);
        assert!(
            matches!(result, Ok(size) if size == viewport()),
            "{result:?}"
        );
        cleanup.notify_one();
    })
    .await;
}

#[tokio::test]
async fn screens_resize_holds_supervisor_slots_until_cleanup_budget_expires() {
    manual_time(async {
        let fixture = screen_fixture().await;
        let reference = fixture.running().await;
        let held_cleanup = Reply::json(
            200,
            json!({"exit_code": 0, "stdout": "", "stderr": "", "truncated": false}),
        )
        .after(Some(Arc::new(Notify::new())));
        for _ in 0..8 {
            fixture
                .server
                .runtime_fault(Action::Abandon, Fault::After(held_cleanup.clone()));
            assert_eq!(
                resize(&fixture, &reference, None).await.unwrap(),
                viewport()
            );
        }
        fixture.server.wait_action(Action::Abandon, 8).await;

        let clock = async {
            fixture.server.wait_uploaded_bundles(9).await;
            for step in 1..20 {
                advance(Duration::from_millis(100)).await;
                let launches = fixture
                    .server
                    .runtime_calls()
                    .into_iter()
                    .filter(|&action| action == Action::Launch)
                    .count();
                assert_eq!(launches, 8, "launches at {} ms of cleanup", step * 100);
            }
            advance(Duration::from_millis(101)).await;
            fixture.server.wait_action(Action::Launch, 9).await;
        };
        let (result, ()) = tokio::join!(resize(&fixture, &reference, None), clock);
        assert_eq!(result.unwrap(), viewport());
    })
    .await;
}

#[tokio::test]
async fn screens_resize_reports_unavailable_for_proven_failures() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    for (case, stdout, code) in [
        (
            "wrong viewport",
            br#"{"version":1,"width":1281,"height":800}"#.as_slice(),
            0,
        ),
        (
            "extra field",
            br#"{"version":1,"width":1280,"height":800,"extra":"private diagnostic"}"#,
            0,
        ),
        ("array", br#"[1,1280,800]"#, 0),
        ("helper failure", ACK, 3),
        ("group stop", ACK, 124),
    ] {
        fixture
            .server
            .fixed_polls(screen_output(stdout, &[], code, true));
        let error = resize(&fixture, &reference, None).await.unwrap_err();
        assert_unavailable(&error, case);
        assert!(!format!("{error} {error:?}").contains("private diagnostic"));
    }
}

#[tokio::test]
async fn screens_resize_keeps_fence_without_a_proven_end() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    let mut no_success = PollStep::running(vec![
        Frame::Start(123),
        Frame::Stdout(ACK.to_vec()),
        Frame::Exit(0, true),
    ]);
    no_success.status = PollStatus::Ended;
    let mut overflow = ACK.to_vec();
    overflow.resize(4097, b' ');
    for (case, polls) in [
        ("supervisor error", screen_output(ACK, &[], 1, true)),
        ("signal exit", screen_output(ACK, &[], 124, false)),
        ("no completion frame", vec![no_success]),
        ("stdout overflow", screen_output(&overflow, &[], 0, true)),
    ] {
        fixture.server.fixed_polls(polls);
        let error = resize(&fixture, &reference, None).await.unwrap_err();
        assert!(
            matches!(error, Error::ScreenViewportResizeUnconfirmed),
            "{case}: {error:?}"
        );
    }
}

#[tokio::test]
async fn screens_resize_keeps_fence_without_killing_after_transport_failure() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    let mut failed = PollStep::running(Vec::new());
    failed.status = PollStatus::Failed;
    fixture
        .server
        .fixed_polls(vec![PollStep::running(vec![Frame::Start(123)]), failed]);
    let result = resize(&fixture, &reference, None).await;
    assert!(matches!(
        result,
        Err(Error::ScreenViewportResizeUnconfirmed)
    ));
    let calls = fixture.server.runtime_calls();
    assert!(calls.contains(&Action::Launch));
    assert!(calls.contains(&Action::Release));
    assert!(
        !calls.contains(&Action::Terminate),
        "runtime calls: {calls:?}"
    );
}

#[tokio::test]
async fn screens_resize_propagates_setup_error_before_launch() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    fixture.server.runtime_fault(
        Action::Controller,
        Fault::Reply(Reply::error(404, "not_found")),
    );
    let result = resize(&fixture, &reference, None).await;
    assert!(matches!(
        result,
        Err(Error::NotFound {
            resource: ResourceKind::Sandbox
        })
    ));
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller]);
}

/// Sends a resize request for the probe viewport.
pub(super) async fn resize(
    fixture: &Fixture,
    reference: &ProviderRef,
    deadline: Option<SystemTime>,
) -> Result<ScreenViewportSize> {
    fixture
        .backend
        .resize_screen_stack(BackendResizeScreenStackRequest {
            sandbox_provider_ref: reference.clone(),
            viewport: viewport(),
            deadline_at: deadline.map(Into::into),
        })
        .await
}

/// Viewport used by the screen probe and resize cases.
pub(super) fn viewport() -> ScreenViewportSize {
    ScreenViewportSize::new(1280, 800).unwrap()
}
