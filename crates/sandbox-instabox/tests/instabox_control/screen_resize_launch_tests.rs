//! Resize reports a safe retry only when it can prove the workload did not start.

use std::time::Duration;

use futures_util::poll;

use super::{
    runtime_timing_tests::ManualClock,
    runtime_transport_tests::EXEC,
    screen_support::{
        RELEASE, SUPERVISE, ScreenFixture, assert_unavailable, assert_unconfirmed, quota,
    },
    support::{
        runtime_routes::finished,
        runtime_state::Fault,
        terminal_fixture::command,
        wire::{Body, Reply},
    },
};

#[tokio::test]
async fn screen_resize_reports_supervisor_failures_before_release() {
    for (case, reply, dispatch) in [
        ("supervisor quota refusal", quota(), false),
        ("lost supervisor reply", lost_exec_reply(), true),
        ("failed supervisor exit", finished(7), true),
    ] {
        let fixture = ScreenFixture::start().await;
        fixture.api.reply_to_exec(EXEC, SUPERVISE, reply, dispatch);

        assert_unavailable(fixture.resize(None).await, case);
        assert_supervise_without_release(&fixture, case);
        assert_eq!(
            fixture
                .api
                .runtime(|runtime| runtime.actions.contains(&"supervise")),
            dispatch,
            "{case}"
        );
    }
}

#[tokio::test]
async fn screen_resize_reports_expired_attach_before_release() {
    let fixture = ScreenFixture::start().await;
    let opened = fixture.api.runtime(|runtime| {
        runtime.fault = Fault::HoldBeforeRelease;
        runtime.opened.clone()
    });
    let _clock = ManualClock::pause();
    let result = fixture.resize(None);
    tokio::pin!(result);
    tokio::select! {
        () = opened.notified() => {}
        result = &mut result => panic!("resize ended before attach opened: {result:?}"),
    }
    tokio::time::advance(Duration::from_millis(14_999)).await;
    assert!(
        poll!(&mut result).is_pending(),
        "resize ended before the deadline"
    );
    tokio::time::advance(Duration::from_millis(1)).await;

    assert_unavailable(result.await, "expired attach");
    assert_supervise_without_release(&fixture, "expired attach");
}

#[tokio::test]
async fn screen_resize_reports_confirmed_release_quota_refusal() {
    let fixture = ScreenFixture::start().await;
    fixture.api.reply_to_exec(EXEC, RELEASE, quota(), false);

    assert_unavailable(fixture.resize(None).await, "release quota refusal");
    assert_one_release_request(&fixture);
    fixture
        .api
        .runtime(|runtime| assert!(!runtime.actions.contains(&"release")));
}

#[tokio::test]
async fn screen_resize_keeps_the_fence_when_the_release_reply_is_lost() {
    let fixture = ScreenFixture::start().await;
    fixture
        .api
        .reply_to_exec(EXEC, RELEASE, lost_exec_reply(), true);

    assert_unconfirmed(fixture.resize(None).await, "lost release reply");
    assert_one_release_request(&fixture);
    fixture
        .api
        .runtime(|runtime| assert!(runtime.actions.contains(&"release")));
}

fn lost_exec_reply() -> Reply {
    Reply {
        status: 200,
        headers: Vec::new(),
        body: Body::Incomplete {
            declared_length: 60,
            prefix: b"{".to_vec(),
            stalled: None,
        },
    }
}

fn assert_supervise_without_release(fixture: &ScreenFixture, case: &str) {
    let requests = fixture.api.captured();
    assert_eq!(
        requests
            .iter()
            .filter(|row| command(row).ends_with(SUPERVISE))
            .count(),
        1,
        "{case}"
    );
    assert!(
        requests.iter().all(|row| !command(row).ends_with(RELEASE)),
        "{case}"
    );
}

fn assert_one_release_request(fixture: &ScreenFixture) {
    let requests = fixture.api.captured();
    assert_eq!(
        requests
            .iter()
            .filter(|row| command(row).ends_with(RELEASE))
            .count(),
        1
    );
}
