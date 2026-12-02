//! One-shot and absolute ingress deadlines over local TLS.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{Error, ProviderRef, SandboxLifecycle, SandboxLifetime, SandboxState};
use serde_json::json;
use tokio::{sync::Notify, time::advance};

use super::{
    ingress_tests::{PORT, assert_unavailable, resolve},
    support::{
        Action, CREATED, Fault, Fixture, Reply, SIGNED_TOKEN, create_request, instance_for,
        manual_time, signed_url_reply,
    },
};

const LIFETIME: u64 = 300;
const DEADLINE: u64 = CREATED + LIFETIME;

#[tokio::test]
async fn ingress_clamps_one_shot_ttl_and_rejects_expiration_after_deadline() {
    let fixture = Fixture::start().await;
    let reference = one_shot(&fixture).await;
    fixture.set_time(CREATED + 200);
    let url = format!(
        "https://{}-4173-{SIGNED_TOKEN}.agent37.app/",
        reference.as_str()
    );

    fixture
        .server
        .signed_url_reply(signed_url_reply(200, &url, PORT, DEADLINE));
    let result = resolve(&fixture, &reference, PORT).await.unwrap();
    assert_eq!(result.upstream_url(), url);

    fixture
        .server
        .signed_url_reply(signed_url_reply(200, &url, PORT, DEADLINE + 1));
    let error = resolve(&fixture, &reference, PORT).await.unwrap_err();
    assert_unavailable(&error, "link outlives the sandbox");

    let calls = fixture.server.requests();
    let mints: Vec<_> = calls
        .iter()
        .filter(|call| call.path.ends_with("/signed-url"))
        .map(|call| &call.body)
        .collect();
    assert_eq!(
        mints,
        [&json!({"port":4173, "ttl_seconds":95, "embed":true}); 2]
    );
}

#[tokio::test]
async fn ingress_checks_one_shot_time_before_sending_guard() {
    let fixture = Fixture::start().await;
    let reference = one_shot(&fixture).await;
    fixture.set_time(DEADLINE - 64);
    let error = resolve(&fixture, &reference, PORT).await.unwrap_err();
    assert_unavailable(&error, "too little time remains");
    fixture.set_time(DEADLINE);
    let error = resolve(&fixture, &reference, PORT).await.unwrap_err();
    assert!(matches!(
        error,
        Error::SandboxStateConflict {
            state: SandboxState::Destroying
        }
    ));
    assert_eq!(fixture.server.runtime_calls(), []);
    let calls = fixture.server.requests();
    assert_eq!(
        calls[1..]
            .iter()
            .map(|call| call.method.as_str())
            .collect::<Vec<_>>(),
        ["GET"; 2]
    );
}

#[tokio::test]
async fn ingress_rechecks_one_shot_time_after_the_guard() {
    let fixture = Fixture::start().await;
    let reference = one_shot(&fixture).await;
    for (index, now) in [DEADLINE - 64, DEADLINE].into_iter().enumerate() {
        fixture.set_time(DEADLINE - 65);
        let release = Arc::new(Notify::new());
        fixture.server.runtime_fault(
            Action::PortGuard,
            Fault::Reply(empty_guard_reply().after(Some(release.clone()))),
        );
        let move_clock = async {
            fixture
                .server
                .wait_action(Action::PortGuard, index + 1)
                .await;
            fixture.set_time(now);
            release.notify_one();
        };
        let (result, ()) = tokio::join!(resolve(&fixture, &reference, PORT), move_clock);
        let error = result.unwrap_err();
        let expected = match now {
            DEADLINE => matches!(
                error,
                Error::SandboxStateConflict {
                    state: SandboxState::Destroying
                }
            ),
            _ => matches!(error, Error::BackendUnavailable { .. }),
        };
        assert!(expected, "time {now}: {error:?}");
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::PortGuard; 2]);
    assert_eq!(fixture.server.requests().len(), 5);
}

#[tokio::test]
async fn ingress_refuses_stopped_instances_before_guard_or_mint() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture.server.status(reference.as_str(), "stopped");
    let error = resolve(&fixture, &reference, PORT).await.unwrap_err();
    assert!(matches!(
        error,
        Error::SandboxStateConflict {
            state: SandboxState::Paused
        }
    ));
    assert_eq!(fixture.server.requests().len(), 2);
    assert_eq!(fixture.server.runtime_calls(), []);
}

#[tokio::test]
async fn ingress_uses_one_budget_for_inspection_guard_and_mint() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        let read = Arc::new(Notify::new());
        let guard = Arc::new(Notify::new());
        let mint = Arc::new(Notify::new());
        let calls = fixture.server.requests();
        let row = instance_for(reference.as_str(), &calls[0].body);
        fixture
            .server
            .reply(Reply::json(200, row).after(Some(read.clone())));
        fixture.server.runtime_fault(
            Action::PortGuard,
            Fault::Reply(empty_guard_reply().after(Some(guard.clone()))),
        );
        let url = format!(
            "https://{}-4173-{SIGNED_TOKEN}.agent37.app/",
            reference.as_str()
        );
        fixture.server.signed_url_reply(
            signed_url_reply(200, &url, PORT, CREATED + 3600).after(Some(mint.clone())),
        );

        let move_clock = async {
            fixture.server.wait_requests(2).await;
            advance(Duration::from_secs(20)).await;
            read.notify_one();
            fixture.server.wait_action(Action::PortGuard, 1).await;
            advance(Duration::from_secs(10)).await;
            guard.notify_one();
            fixture.server.wait_requests(4).await;
            advance(Duration::from_secs(31)).await;
            mint.notify_one();
        };
        let (result, ()) = tokio::join!(resolve(&fixture, &reference, PORT), move_clock);
        assert_unavailable(&result.unwrap_err(), "mint reply exceeds the call budget");
        assert_eq!(fixture.server.requests().len(), 4);
    })
    .await;
}

async fn one_shot(fixture: &Fixture) -> ProviderRef {
    fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(LIFETIME),
        }))
        .await
        .unwrap()
        .provider_ref
}

fn empty_guard_reply() -> Reply {
    Reply::json(
        200,
        json!({"exit_code":0, "stdout":"", "stderr":"", "truncated":false}),
    )
}
