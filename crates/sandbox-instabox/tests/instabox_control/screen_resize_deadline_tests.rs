//! Resize manifests and launch cutoffs in both deadline modes.

use std::time::{Duration, SystemTime};

use sandbox_interface::{Error, SandboxState};
use serde_json::json;

use super::{
    runtime_access_tests::{logged, logs},
    runtime_timing_tests::ManualClock,
    screen_support::{ACK, HELPER, ScreenFixture, assert_unavailable, viewport, with_stdout},
    support::{
        resumable::{MACHINE_PATH, call_targets, observation},
        state::MACHINE_ID,
        wire::{Body, Reply, ReplyHold},
    },
};

const SUPERVISOR: &str = include_str!(
    "../../../sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py"
);

#[tokio::test]
async fn screen_resize_with_deadline_refuses_idle_suspension_without_exec() {
    let fixture = ScreenFixture::start().await;
    fixture
        .api
        .put_machine(observation("suspended", "idle_auto_pause"));
    logs(
        &fixture.api,
        MACHINE_ID,
        &[logged(MACHINE_ID, "suspend", "succeeded", Some("idle"))],
    );
    fixture
        .api
        .runtime(|runtime| runtime.screen.resize.push_back(with_stdout(ACK)));

    let deadline = SystemTime::now() + Duration::from_secs(13);
    let result = fixture.resize(Some(deadline)).await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Paused
            })
        ),
        "{result:?}"
    );
    assert_eq!(
        call_targets(&fixture.api.captured()),
        [("GET", MACHINE_PATH)]
    );
    assert_eq!(fixture.api.machine(MACHINE_ID)["state"], "suspended");
}

#[tokio::test]
async fn screen_resize_caps_a_later_deadline_at_eighteen_seconds() {
    let fixture = ScreenFixture::start().await;
    fixture
        .api
        .runtime(|runtime| runtime.screen.resize.push_back(with_stdout(ACK)));

    let deadline = SystemTime::now() + Duration::from_secs(60);
    let result = fixture.resize(Some(deadline)).await;
    assert!(
        matches!(result, Ok(value) if value == viewport()),
        "{result:?}"
    );
    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.manifests.len(), 1);
        let manifest = &runtime.manifests[0];
        assert_eq!(manifest["timeout_ms"], 18_000);
        assert_eq!(manifest["args"][4], "15000");
    });
}

#[tokio::test]
async fn screen_resize_sends_the_exact_supervisor_in_both_deadline_modes() {
    let fixture = ScreenFixture::start().await;
    fixture.api.runtime(|runtime| {
        runtime
            .screen
            .resize
            .extend([with_stdout(ACK), with_stdout(ACK)]);
    });

    let result = fixture.resize(None).await;
    assert!(
        matches!(result, Ok(value) if value == viewport()),
        "default deadline: {result:?}"
    );
    let deadline = SystemTime::now() + Duration::from_secs(13);
    let result = fixture.resize(Some(deadline)).await;
    assert!(
        matches!(result, Ok(value) if value == viewport()),
        "explicit deadline: {result:?}"
    );

    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.manifests.len(), 2);
        let mut timeouts = Vec::new();
        for manifest in &runtime.manifests {
            let budget: u64 = manifest["args"][4].as_str().unwrap().parse().unwrap();
            let timeout = manifest["timeout_ms"].as_u64().unwrap();
            assert!(budget > 0);
            assert_eq!(budget + 3000, timeout);
            assert_eq!(
                manifest,
                &json!({
                    "operation": "process", "command": "/usr/bin/python3", "cwd": null, "envs": {},
                    "args": ["-I", "-S", "-c", SUPERVISOR, budget.to_string(), HELPER, "resize", "1280", "800"],
                    "timeout_ms": timeout,
                })
            );
            timeouts.push(timeout);
        }
        assert_eq!(timeouts[0], 15_000);
        assert!(timeouts[1] <= 13_000, "explicit timeout: {}", timeouts[1]);
    });
}

#[tokio::test]
async fn screen_resize_refuses_an_expired_deadline_without_a_request() {
    let fixture = ScreenFixture::start().await;
    let deadline = SystemTime::now() - Duration::from_secs(1);
    assert_unavailable(fixture.resize(Some(deadline)).await, "expired deadline");
    assert!(fixture.api.captured().is_empty());
}

#[tokio::test]
async fn screen_resize_refuses_launch_when_access_consumes_the_execution_budget() {
    let fixture = ScreenFixture::start().await;
    fixture
        .api
        .runtime(|runtime| runtime.screen.resize.push_back(with_stdout(ACK)));
    let hold = ReplyHold::default();
    fixture.api.reply_once(
        "GET",
        MACHINE_PATH,
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Held {
                bytes: serde_json::to_vec(&fixture.api.machine(MACHINE_ID)).unwrap(),
                hold: hold.clone(),
            },
        },
    );
    let _clock = ManualClock::pause();
    let result = fixture.resize(None);
    tokio::pin!(result);
    tokio::select! {
        () = hold.received.notified() => {}
        result = &mut result => panic!("resize ended before the machine read: {result:?}"),
    }
    tokio::time::advance(Duration::from_secs(12) - Duration::from_micros(500)).await;
    hold.resume.notify_one();

    assert_unavailable(result.await, "access used the execution budget");
    fixture.api.runtime(|runtime| {
        assert!(runtime.actions.contains(&"bootstrap"));
        assert!(!runtime.actions.contains(&"supervise"));
    });
}
