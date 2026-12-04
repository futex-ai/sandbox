//! Resize reports a safe retry only when it can prove the workload did not start.

use super::{
    runtime_transport_tests::EXEC,
    screen_support::{ScreenFixture, assert_unavailable, assert_unconfirmed},
    support::{
        state::provider_error,
        terminal_fixture::command,
        wire::{Body, Reply},
    },
};

const SUPERVISE: &str = " supervise detached";
const RELEASE: &str = " release";

#[tokio::test]
async fn screen_resize_reports_quota_refusal_before_release() {
    let fixture = ScreenFixture::start().await;
    fixture.api.reply_to_exec(EXEC, SUPERVISE, quota(), false);

    assert_unavailable(fixture.resize(None).await, "supervisor quota refusal");
    let requests = fixture.api.captured();
    assert_eq!(
        requests
            .iter()
            .filter(|row| command(row).ends_with(SUPERVISE))
            .count(),
        1
    );
    assert!(requests.iter().all(|row| !command(row).ends_with(RELEASE)));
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
    fixture.api.reply_to_exec(
        EXEC,
        RELEASE,
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Incomplete {
                declared_length: 60,
                prefix: b"{".to_vec(),
                stalled: None,
            },
        },
        true,
    );

    assert_unconfirmed(fixture.resize(None).await, "lost release reply");
    assert_one_release_request(&fixture);
    fixture
        .api
        .runtime(|runtime| assert!(runtime.actions.contains(&"release")));
}

fn quota() -> Reply {
    provider_error(429, "quota_exceeded", true, None, None)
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
