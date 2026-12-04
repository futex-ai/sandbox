//! Screen helper setup and discovery through the InstaBox runtime access gate.

use sandbox_interface::{Error, SandboxState};
use serde_json::json;

use super::{
    runtime_access_tests::{LOGS_PATH, logged, logs},
    runtime_transport_tests::EXEC,
    screen_support::{
        CAPABILITIES, HELPER, PRIVATE_STDERR, PRIVATE_STDOUT, SUPERVISE, ScreenFixture,
        assert_unavailable, oversized_stderr, oversized_stdout, quota, ready, with_stdout,
    },
    support::{
        resumable::{MACHINE_PATH, observation},
        runtime_routes::finished,
        screen_replies::ScreenReply,
        state::MACHINE_ID,
        terminal_fixture::command,
    },
};

#[tokio::test]
async fn screen_ensure_runs_each_helper_after_access_and_stays_ready() {
    let fixture = ScreenFixture::start().await;
    fixture.api.runtime(|runtime| {
        for _ in 0..2 {
            runtime.screen.ensure.push_back(ScreenReply::default());
            runtime
                .screen
                .capabilities
                .push_back(with_stdout(CAPABILITIES));
        }
    });

    for _ in 0..2 {
        let result = fixture.ensure().await;
        assert!(
            matches!(result, Ok(value) if value == ready(true)),
            "{result:?}"
        );
    }

    let requests = fixture.api.captured();
    let access_and_bootstrap: Vec<_> = requests
        .iter()
        .filter(|call| call.path == MACHINE_PATH || command(call).contains(" boundary_entry "))
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect();
    assert_eq!(
        access_and_bootstrap,
        [("GET", MACHINE_PATH), ("POST", EXEC)].repeat(4)
    );
    fixture.api.runtime(|runtime| {
        let expected = [
            ("ensure", 300_000),
            ("capabilities", 15_000),
            ("ensure", 300_000),
            ("capabilities", 15_000),
        ]
        .map(|(action, timeout)| {
            json!({
                "operation": "process", "command": HELPER, "args": [action],
                "cwd": null, "envs": {}, "timeout_ms": timeout,
            })
        });
        assert_eq!(runtime.manifests, expected);
    });
}

#[tokio::test]
async fn screen_ensure_stops_on_failed_or_overflowing_output() {
    for (case, exited, output) in [
        (
            "nonzero exit",
            true,
            ScreenReply {
                stdout: PRIVATE_STDOUT.as_bytes().to_vec(),
                stderr: PRIVATE_STDERR.as_bytes().to_vec(),
                exit_code: 7,
            },
        ),
        ("signal", false, with_stdout(PRIVATE_STDOUT.as_bytes())),
        (
            "stdout overflow",
            true,
            with_stdout(&oversized_stdout(PRIVATE_STDOUT.as_bytes())),
        ),
        (
            "stderr overflow",
            true,
            ScreenReply {
                stderr: oversized_stderr(),
                ..Default::default()
            },
        ),
    ] {
        let fixture = ScreenFixture::start().await;
        fixture.api.runtime(|runtime| {
            runtime.exited = exited;
            runtime.screen.ensure.push_back(output);
        });

        assert_unavailable(fixture.ensure().await, case);
        fixture.api.runtime(|runtime| {
            assert_eq!(runtime.manifests.len(), 1, "{case}");
            assert_eq!(runtime.manifests[0]["args"], json!(["ensure"]), "{case}");
        });
    }
}

#[tokio::test]
async fn screen_capabilities_fall_back_after_refusal_failure_or_overflow() {
    for (case, output) in [
        ("refused reply", Some(with_stdout(b"invalid capabilities"))),
        (
            "nonzero exit",
            Some(ScreenReply {
                exit_code: 7,
                ..with_stdout(CAPABILITIES)
            }),
        ),
        (
            "overflow",
            Some(with_stdout(&oversized_stdout(CAPABILITIES))),
        ),
        ("discovery quota refusal", None),
    ] {
        let fixture = ScreenFixture::start().await;
        if output.is_none() {
            fixture
                .api
                .reply_to_exec(EXEC, SUPERVISE, finished(0), true);
            fixture.api.reply_to_exec(EXEC, SUPERVISE, quota(), false);
        }
        fixture.api.runtime(|runtime| {
            runtime.screen.ensure.push_back(ScreenReply::default());
            runtime.screen.capabilities.extend(output);
        });

        let result = fixture.ensure().await;
        assert!(
            matches!(result, Ok(value) if value == ready(false)),
            "{case}: {result:?}"
        );
    }
}

#[tokio::test]
async fn screen_calls_refuse_manual_suspend_before_exec() {
    let fixture = ScreenFixture::start().await;
    fixture
        .api
        .put_machine(observation("suspended", "idle_auto_pause"));
    logs(
        &fixture.api,
        MACHINE_ID,
        &[logged(MACHINE_ID, "suspend", "succeeded", Some("manual"))],
    );

    let ensure = fixture.ensure().await;
    let resize = fixture.resize(None).await;
    for (case, result) in [
        ("ensure", ensure.map(|_| ())),
        ("resize", resize.map(|_| ())),
    ] {
        assert!(
            matches!(
                result,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Paused
                })
            ),
            "{case}: {result:?}"
        );
    }
    let requests = fixture.api.captured();
    let routes: Vec<_> = requests
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect();
    assert_eq!(
        routes,
        [("GET", MACHINE_PATH), ("GET", LOGS_PATH)].repeat(2)
    );
}
