//! Screen deadlines with manual Tokio time and gated HTTPS replies.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use sandbox_interface::{Error, ProviderRef, SandboxLifecycle, SandboxState};
use serde_json::json;
use tokio::{sync::Notify, time::advance};

use super::{
    ingress_tests::assert_unavailable,
    screen_resize_tests::{resize, viewport},
    screen_stack_tests::screen_fixture,
    support::{
        ACK, Action, Fault, Frame, INSTANCE_ID, INSTANCES, PollStep, Reply, instance_for,
        manual_time,
    },
};

#[tokio::test]
async fn screens_resize_rejects_expired_or_short_deadlines_before_request() {
    let fixture = screen_fixture().await;
    let reference = ProviderRef::new(INSTANCE_ID);
    for deadline in [
        SystemTime::now() - Duration::from_secs(1),
        SystemTime::now() + Duration::from_secs(20),
    ] {
        let error = resize(&fixture, &reference, Some(deadline))
            .await
            .unwrap_err();
        assert_unavailable(&error, "no time for helper execution");
    }
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test]
async fn screens_resize_with_deadline_leaves_sleeping_instance_paused() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    fixture.server.status(reference.as_str(), "sleeping");
    let result = resize(
        &fixture,
        &reference,
        Some(SystemTime::now() + Duration::from_secs(60)),
    )
    .await;
    assert!(matches!(
        result,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Paused
        })
    ));
    assert_eq!(fixture.server.requests().len(), 2);
    assert!(fixture.server.runtime_calls().is_empty());

    let result = resize(&fixture, &reference, None).await;
    assert!(
        matches!(result, Ok(size) if size == viewport()),
        "resize without a deadline: {result:?}"
    );
    let sandbox = fixture.backend.inspect_sandbox(reference).await.unwrap();
    assert_eq!(sandbox.state, SandboxState::Ready);
}

#[tokio::test]
async fn screens_resize_with_deadline_refuses_a_waking_instance_on_the_first_read() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    let mut waking = instance_for(reference.as_str(), &fixture.server.requests()[0].body);
    waking["status"] = json!("waking");
    fixture.server.reply(Reply::json(200, waking));

    let result = resize(
        &fixture,
        &reference,
        Some(SystemTime::now() + Duration::from_secs(60)),
    )
    .await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Paused
            })
        ),
        "first access read: {result:?}"
    );
    assert_eq!(fixture.server.requests().len(), 2);
    assert!(fixture.server.runtime_calls().is_empty());
}

#[tokio::test]
async fn screens_resize_shortens_supervisor_execution_to_fit_caller_deadline() {
    manual_time(async {
        let fixture = screen_fixture().await;
        let reference = fixture.running().await;
        let deadline = SystemTime::now() + Duration::from_secs(30);
        assert_eq!(
            resize(&fixture, &reference, Some(deadline)).await.unwrap(),
            viewport()
        );
        let manifest = fixture.server.manifests().pop().unwrap();
        let execution = manifest["args"][10]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap();
        let outer = manifest["timeout_ms"].as_u64().unwrap();
        assert_eq!(execution + 20_000, outer);
        assert!((1..15_000).contains(&execution));
        let instance_path = format!("{INSTANCES}/{}", reference.as_str());
        assert_eq!(
            fixture
                .server
                .requests()
                .iter()
                .take_while(|call| !call.path.ends_with("/exec"))
                .filter(|call| call.method == "GET" && call.path == instance_path)
                .count(),
            1
        );
    })
    .await;
}

#[tokio::test]
async fn screens_resize_drops_prepared_stream_when_setup_leaves_too_little_time() {
    manual_time(async {
        let fixture = screen_fixture().await;
        let reference = fixture.running().await;
        let bootstrap = Arc::new(Notify::new());
        fixture.server.runtime_fault(
            Action::Bootstrap,
            Fault::Reply(
                Reply::json(
                    200,
                    json!({"exit_code":0, "stdout":"", "stderr":"", "truncated":false}),
                )
                .after(Some(bootstrap.clone())),
            ),
        );
        let consume_setup = async {
            fixture.server.wait_action(Action::Bootstrap, 1).await;
            advance(Duration::from_millis(15_001)).await;
            bootstrap.notify_one();
        };
        let (result, ()) = tokio::join!(resize(&fixture, &reference, None), consume_setup);
        assert_unavailable(&result.unwrap_err(), "execution and report no longer fit");
        fixture.server.wait_action(Action::Abandon, 1).await;
        assert_eq!(fixture.server.manifests().len(), 1);
        assert!(!fixture.server.runtime_calls().contains(&Action::Launch));
    })
    .await;
}

#[tokio::test]
async fn screens_resize_refuses_release_after_the_setup_cutoff() {
    manual_time(async {
        let fixture = screen_fixture().await;
        let reference = fixture.running().await;
        let launch = Arc::new(Notify::new());
        fixture.server.runtime_fault(
            Action::Launch,
            Fault::After(Reply::json(200, json!({"pid":42})).after(Some(launch.clone()))),
        );
        let miss_cutoff = async {
            fixture.server.wait_action(Action::Launch, 1).await;
            advance(Duration::from_millis(15_001)).await;
            launch.notify_one();
        };

        let (result, ()) = tokio::join!(resize(&fixture, &reference, None), miss_cutoff);
        assert!(
            matches!(result, Err(Error::BackendUnavailable { .. })),
            "resize after the release cutoff: {result:?}"
        );
        assert!(!fixture.server.runtime_calls().contains(&Action::Release));
    })
    .await;
}

#[tokio::test]
async fn screens_resize_reports_unavailable_when_the_supervisor_never_releases() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    let failed_poll = json!({"offset":0, "data":"", "status":"failed"});
    fixture.server.runtime_fault(
        Action::Poll,
        Fault::Reply(Reply::json(
            200,
            json!({"exit_code":0, "stdout":failed_poll.to_string(), "stderr":"", "truncated":false}),
        )),
    );

    let result = resize(&fixture, &reference, None).await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { .. })),
        "resize before release: {result:?}"
    );
    assert!(!fixture.server.runtime_calls().contains(&Action::Release));
}

#[tokio::test]
async fn screens_resize_keeps_fence_when_report_misses_the_outer_deadline() {
    manual_time(async {
        let fixture = screen_fixture().await;
        let reference = fixture.running().await;
        let read = Arc::new(Notify::new());
        let start = Arc::new(Notify::new());
        let report = Arc::new(Notify::new());
        let row = instance_for(reference.as_str(), &fixture.server.requests()[0].body);
        fixture
            .server
            .reply(Reply::json(200, row).after(Some(read.clone())));
        fixture.server.fixed_polls(vec![
            PollStep::running(vec![Frame::Start(123)]).gated(start.clone()),
            PollStep::running(vec![
                Frame::Stdout(ACK.to_vec()),
                Frame::Exit(0, true),
                Frame::Success,
            ])
            .gated(report.clone()),
        ]);
        let deadline = SystemTime::now() + Duration::from_secs(60);
        let miss_deadline = async {
            fixture.server.wait_requests(2).await;
            advance(Duration::from_secs(2)).await;
            read.notify_one();
            fixture.server.wait_action(Action::Poll, 2).await;
            advance(Duration::from_secs(16)).await;
            start.notify_one();
            fixture.server.wait_action(Action::Poll, 3).await;
            advance(Duration::from_millis(17_001)).await;
            report.notify_one();
        };
        let (result, ()) =
            tokio::join!(resize(&fixture, &reference, Some(deadline)), miss_deadline);
        assert!(matches!(
            result,
            Err(Error::ScreenViewportResizeUnconfirmed)
        ));
        assert!(fixture.server.runtime_calls().contains(&Action::Launch));
    })
    .await;
}
