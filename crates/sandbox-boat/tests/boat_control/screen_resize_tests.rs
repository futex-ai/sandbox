//! Boat resize acknowledgment and termination through the production runtime.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use sandbox_interface::{
    BackendResizeScreenStackRequest, Error, ProviderRef, Result, SandboxScreens, ScreenViewportSize,
};
use serde_json::json;
use tokio::{sync::Notify, time};

use super::{
    access_gate_tests::{idle_sandbox, sandbox_path},
    screen_stack_tests::{
        ACK, HELPER, PRIVATE_STDERR, PRIVATE_STDOUT, assert_redacted, assert_unavailable,
        padded_stdout, screen_fixture, set_process_output, viewport, with_stdout,
    },
    support::{
        fixture::Fixture,
        runtime_state::{Fault, ProcessOutput},
        state::{CAPTURE_SOURCE, Override},
        wire::{Reply, Segment},
    },
};

#[tokio::test]
async fn screen_resize_uses_the_exact_viewport_and_supervises_both_deadline_modes() {
    let fixture = screen_fixture().await;
    for process in [1, 2] {
        set_process_output(
            &fixture,
            process,
            ProcessOutput {
                stderr: PRIVATE_STDERR.as_bytes().to_vec(),
                ..with_stdout(ACK)
            },
        );
    }

    assert_eq!(resize(&fixture, None).await.unwrap(), viewport());
    let deadline = SystemTime::now() + Duration::from_secs(13);
    assert_eq!(resize(&fixture, Some(deadline)).await.unwrap(), viewport());

    let state = fixture.state.lock().unwrap();
    let manifests = &state.runtime.manifests;
    assert_eq!(manifests.len(), 2);
    let mut budgets = Vec::new();
    for manifest in manifests {
        assert_eq!(manifest["command"], "/usr/bin/python3");
        assert_eq!(manifest["envs"], json!({}));
        let args = manifest["args"].as_array().unwrap();
        assert_eq!(&args[..3], [json!("-I"), json!("-S"), json!("-c")]);
        assert_eq!(
            &args[5..],
            [json!(HELPER), json!("resize"), json!("1280"), json!("800")]
        );
        let budget: u64 = args[4].as_str().unwrap().parse().unwrap();
        let timeout = manifest["timeout_ms"].as_u64().unwrap();
        assert!(budget > 0);
        assert_eq!(budget + 3000, timeout);
        budgets.push(timeout);
    }
    assert_eq!(budgets[0], 15_000);
    assert!(budgets[1] <= 13_000);
}

#[tokio::test]
async fn screen_resize_with_an_expired_deadline_never_dispatches() {
    let fixture = screen_fixture().await;
    let deadline = SystemTime::now() - Duration::from_secs(1);
    let error = resize(&fixture, Some(deadline)).await.unwrap_err();
    assert_unavailable(&error, "expired deadline");
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn screen_resize_does_not_dispatch_when_access_leaves_only_cleanup_time() {
    let fixture = screen_fixture().await;
    set_process_output(&fixture, 1, with_stdout(ACK));
    let read_started = Arc::new(Notify::new());
    let finish_read = Arc::new(Notify::new());
    let mut reply = Reply::json(
        200,
        json!({
            "ok": true, "type": "sandbox.info", "sandbox": idle_sandbox(),
        }),
    );
    reply.segments = vec![
        Segment {
            bytes: Vec::new(),
            wait: None,
            sent: Some(read_started.clone()),
        },
        Segment {
            bytes: Vec::new(),
            wait: Some(finish_read.clone()),
            sent: None,
        },
    ];
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "GET".to_owned(),
        path: sandbox_path(),
        reply,
    });

    let operation = resize(&fixture, None);
    tokio::pin!(operation);
    tokio::select! {
        () = read_started.notified() => {}
        result = &mut operation => panic!("resize ended before the access read: {result:?}"),
    }
    time::pause();
    time::advance(Duration::from_secs(13)).await;
    time::resume();
    finish_read.notify_one();

    let error = operation.await.unwrap_err();
    assert_unavailable(&error, "access consumed the execution budget");
    assert!(
        fixture
            .captured()
            .iter()
            .all(|request| request.body["detached"] != true)
    );
}

#[tokio::test]
async fn screen_resize_rejects_an_inexact_acknowledgment_after_a_confirmed_exit() {
    for (case, stdout) in [
        (
            "extra field",
            br#"{"version":1,"width":1280,"height":800,"extra":"fixture-secret-stdout"}"#
                .as_slice(),
        ),
        ("wrong size", br#"{"version":1,"width":1281,"height":800}"#),
        (
            "wrong version",
            br#"{"version":2,"width":1280,"height":800}"#,
        ),
        (
            "duplicate field",
            br#"{"version":1,"width":1280,"height":800,"height":800}"#,
        ),
        ("array", br#"[1,1280,800]"#),
    ] {
        let fixture = screen_fixture().await;
        set_process_output(
            &fixture,
            1,
            ProcessOutput {
                stderr: PRIVATE_STDERR.as_bytes().to_vec(),
                ..with_stdout(stdout)
            },
        );

        let error = resize(&fixture, None).await.unwrap_err();
        assert_unavailable(&error, case);
        assert_redacted(&error);
    }
}

#[tokio::test]
async fn screen_resize_requires_complete_bounded_output() {
    for (case, output) in [
        ("stdout overflow", with_stdout(&padded_stdout(ACK))),
        (
            "stderr overflow",
            ProcessOutput {
                stderr: vec![b'x'; 64 * 1024 + 1],
                ..with_stdout(ACK)
            },
        ),
    ] {
        let fixture = screen_fixture().await;
        set_process_output(&fixture, 1, output);
        let error = resize(&fixture, None).await.unwrap_err();
        assert!(
            matches!(error, Error::ScreenViewportResizeUnconfirmed),
            "{case}: {error:?}"
        );
    }
}

#[tokio::test]
async fn screen_resize_reports_unavailable_for_helper_failure_or_confirmed_group_kill() {
    for (case, code) in [
        ("helper failed before cutoff", 3),
        ("group killed at timeout", 124),
    ] {
        let fixture = screen_fixture().await;
        set_process_output(
            &fixture,
            1,
            ProcessOutput {
                code,
                ..with_stdout(ACK)
            },
        );
        let error = resize(&fixture, None).await.unwrap_err();
        assert_unavailable(&error, case);
    }
}

#[tokio::test]
async fn screen_resize_keeps_its_fence_after_launcher_start_failure_or_signal() {
    for (case, exited, code, fault) in [
        ("helper launch failed", true, 1, Fault::None),
        ("resize launcher signaled", false, 124, Fault::None),
        ("Boat launcher signaled", true, 0, Fault::SupervisorSignal),
        ("trusted completion missing", true, 0, Fault::MissingSuccess),
    ] {
        let fixture = screen_fixture().await;
        {
            let mut state = fixture.state.lock().unwrap();
            state.runtime.exited = exited;
            state.runtime.fault = fault;
        }
        set_process_output(
            &fixture,
            1,
            ProcessOutput {
                code,
                ..with_stdout(ACK)
            },
        );

        let error = resize(&fixture, None).await.unwrap_err();
        assert!(
            matches!(error, Error::ScreenViewportResizeUnconfirmed),
            "{case}: {error:?}"
        );
        assert_redacted(&error);
    }
}

#[tokio::test]
async fn screen_resize_keeps_its_fence_after_a_transport_error() {
    let fixture = screen_fixture().await;
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "GET".to_owned(),
        path: format!(
            "{}/commands/1/stream?stdoutOffset=0&stderrOffset=0",
            sandbox_path()
        ),
        reply: Reply::json(503, json!({"message": PRIVATE_STDOUT})),
    });

    let error = resize(&fixture, None).await.unwrap_err();
    assert!(matches!(error, Error::ScreenViewportResizeUnconfirmed));
    assert_redacted(&error);
}

#[tokio::test]
async fn screen_resize_keeps_its_fence_when_cleanup_cannot_be_confirmed() {
    let fixture = screen_fixture().await;
    {
        let mut state = fixture.state.lock().unwrap();
        state.runtime.fault = Fault::WrongAttempt;
        state.runtime.cleanup_failure = true;
    }

    let error = resize(&fixture, None).await.unwrap_err();
    assert!(matches!(error, Error::ScreenViewportResizeUnconfirmed));
    assert_redacted(&error);
    let state = fixture.state.lock().unwrap();
    assert_eq!(state.runtime.actions, ["release", "terminate", "stop"]);
    assert_eq!(state.runtime.staging.len(), 1);
}

pub(super) async fn resize(
    fixture: &Fixture,
    deadline: Option<SystemTime>,
) -> Result<ScreenViewportSize> {
    fixture
        .backend
        .resize_screen_stack(BackendResizeScreenStackRequest {
            sandbox_provider_ref: ProviderRef::new(CAPTURE_SOURCE),
            viewport: viewport(),
            deadline_at: deadline.map(Into::into),
        })
        .await
}
