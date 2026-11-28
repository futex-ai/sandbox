//! Boat screen setup, capability discovery, and independent probe coverage.

use std::time::Duration;

use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::{
    BackendEnsureScreenStackRequest, BackendResizeScreenStackRequest, Error, ProviderRef, Result,
    SandboxLifetime, SandboxScreens, SandboxState, ScreenStackCapabilities, ScreenStackOutcome,
    ScreenViewportSize, exercise_screens,
};
use serde_json::json;

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    support::{fixture::Fixture, runtime_state::ProcessOutput, state::CAPTURE_SOURCE},
};

const CAPABILITIES: &[u8] = br#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#;
pub(super) const ACK: &[u8] = br#"{"version":1,"width":1280,"height":800}"#;
pub(super) const HELPER: &str = "/opt/screen/test'helper;$fixture";
pub(super) const PRIVATE_STDOUT: &str = "fixture-secret-stdout";
pub(super) const PRIVATE_STDERR: &str = "fixture-secret-stderr";

#[tokio::test]
async fn screen_ensure_is_idempotent_and_runs_each_helper_after_access() {
    let fixture = screen_fixture().await;
    set_process_output(&fixture, 2, with_stdout(CAPABILITIES));
    set_process_output(&fixture, 4, with_stdout(CAPABILITIES));

    for _ in 0..2 {
        assert_eq!(ensure(&fixture).await.unwrap(), ready(true));
    }

    let path = sandbox_path();
    let commands = format!("{path}/commands");
    let requests = fixture.captured();
    let access_and_launch = requests
        .iter()
        .filter(|call| call.path == path || call.body["detached"] == true)
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        access_and_launch,
        [
            ("GET", path.as_str()),
            ("PATCH", path.as_str()),
            ("POST", commands.as_str())
        ]
        .repeat(4)
    );

    let state = fixture.state.lock().unwrap();
    assert_eq!(state.runtime.manifests.len(), 4);
    for (manifest, (action, timeout)) in state.runtime.manifests.iter().zip([
        ("ensure", 300_000),
        ("capabilities", 15_000),
        ("ensure", 300_000),
        ("capabilities", 15_000),
    ]) {
        assert_eq!(manifest["command"], HELPER);
        assert_eq!(manifest["args"], json!([action]));
        assert_eq!(manifest["cwd"], json!(null));
        assert_eq!(manifest["envs"], json!({}));
        assert_eq!(manifest["timeout_ms"], timeout);
    }
}

#[tokio::test]
async fn screen_ensure_rejects_failed_and_overflowing_helpers_without_discovery() {
    for (case, output) in [
        (
            "helper failure",
            ProcessOutput {
                stdout: PRIVATE_STDOUT.as_bytes().to_vec(),
                stderr: PRIVATE_STDERR.as_bytes().to_vec(),
                code: 7,
            },
        ),
        ("stdout overflow", with_stdout(&[b'x'; 4097])),
        (
            "stderr overflow",
            ProcessOutput {
                stderr: vec![b'x'; 64 * 1024 + 1],
                ..Default::default()
            },
        ),
    ] {
        let fixture = screen_fixture().await;
        set_process_output(&fixture, 1, output);

        let error = ensure(&fixture).await.unwrap_err();
        assert_unavailable(&error, case);
        assert_redacted(&error);
        assert_eq!(
            fixture.state.lock().unwrap().runtime.manifests.len(),
            1,
            "{case}"
        );
    }
}

#[tokio::test]
async fn screen_capabilities_require_a_supported_envelope_and_bounded_normal_exit() {
    let mut wrong_version: serde_json::Value = serde_json::from_slice(CAPABILITIES).unwrap();
    wrong_version["version"] = json!(2);
    let mut wrong_area: serde_json::Value = serde_json::from_slice(CAPABILITIES).unwrap();
    wrong_area["viewport"]["max_pixels"] = json!(8294399);
    for (case, output) in [
        ("malformed", with_stdout(b"not-json")),
        ("wrong version", with_stdout(&serde_json::to_vec(&wrong_version).unwrap())),
        ("wrong viewport", with_stdout(&serde_json::to_vec(&wrong_area).unwrap())),
        (
            "array envelope",
            with_stdout(br#"[1,{"dynamic_resize":true},{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}]"#),
        ),
        ("overflow", with_stdout(&padded_stdout(CAPABILITIES))),
        ("nonzero exit", ProcessOutput { code: 7, ..with_stdout(CAPABILITIES) }),
    ] {
        let fixture = screen_fixture().await;
        set_process_output(&fixture, 2, output);
        assert_eq!(ensure(&fixture).await.unwrap(), ready(false), "{case}");
    }
}

#[tokio::test]
async fn screen_calls_refuse_a_stopped_sandbox_before_launch() {
    let fixture = screen_fixture().await;
    let mut row = idle_sandbox();
    row["state"] = json!("archived");
    put_sandbox(&fixture, row);

    let ensure_error = ensure(&fixture).await.unwrap_err();
    let resize_error = fixture
        .backend
        .resize_screen_stack(BackendResizeScreenStackRequest {
            sandbox_provider_ref: ProviderRef::new(CAPTURE_SOURCE),
            viewport: viewport(),
            deadline_at: None,
        })
        .await
        .unwrap_err();
    for error in [ensure_error, resize_error] {
        assert!(matches!(
            error,
            Error::SandboxStateConflict {
                state: SandboxState::Paused
            }
        ));
    }
    let path = sandbox_path();
    let requests = fixture.captured();
    assert_eq!(
        requests
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [("GET", path.as_str()); 2]
    );
}

#[tokio::test]
async fn screen_probe_keeps_the_snapshot_source_and_destroys_its_sandbox_on_success_or_failure() {
    for code in [0, 3] {
        let fixture = screen_fixture().await;
        set_process_output(&fixture, 2, with_stdout(CAPABILITIES));
        set_process_output(&fixture, 4, with_stdout(CAPABILITIES));
        set_process_output(
            &fixture,
            5,
            ProcessOutput {
                code,
                ..with_stdout(ACK)
            },
        );

        let result = exercise_screens(
            &fixture.backend,
            &fixture.backend,
            "general",
            SandboxLifetime::OneShot {
                max_lifetime: Duration::from_secs(60),
            },
            Some(ProviderRef::new("capture-name")),
        )
        .await;
        assert!(
            matches!((&result, code), (Ok(()), 0))
                || matches!((&result, code), (Err(Error::BackendUnavailable { backend_id }), 3) if backend_id == "boat"),
            "{result:?}"
        );

        let state = fixture.state.lock().unwrap();
        let created = &state.requests[0];
        assert_eq!(created.body["from"], "capture-name");
        assert_eq!(created.body["snapshots"], false);
        assert_eq!(created.body["ttlSeconds"], 60);
        assert_eq!(state.runtime.manifests.len(), 5);
        assert_eq!(
            state
                .requests
                .iter()
                .filter(|call| call.method == "PATCH")
                .count(),
            0
        );
        assert_eq!(
            state
                .sandboxes
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [CAPTURE_SOURCE]
        );
        let deleted = state
            .requests
            .iter()
            .filter(|call| call.method == "DELETE")
            .collect::<Vec<_>>();
        assert_eq!(deleted.len(), 1);
        assert!(deleted[0].path.starts_with("/api/v1/sandboxes/"));
    }
}

pub(super) async fn screen_fixture() -> Fixture {
    let conventions = BoatRuntimeConventions::default()
        .with_screen_helper_path(HELPER)
        .unwrap();
    let fixture = Fixture::start_with_conventions(conventions).await;
    put_sandbox(&fixture, idle_sandbox());
    fixture
}

pub(super) fn set_process_output(fixture: &Fixture, process: u64, output: ProcessOutput) {
    fixture
        .state
        .lock()
        .unwrap()
        .runtime
        .process_outputs
        .insert(process, output);
}

pub(super) fn with_stdout(stdout: &[u8]) -> ProcessOutput {
    ProcessOutput {
        stdout: stdout.to_vec(),
        ..Default::default()
    }
}

pub(super) fn padded_stdout(stdout: &[u8]) -> Vec<u8> {
    let mut padded = stdout.to_vec();
    padded.resize(4097, b' ');
    padded
}

pub(super) fn viewport() -> ScreenViewportSize {
    ScreenViewportSize::new(1280, 800).unwrap()
}

pub(super) fn assert_unavailable(error: &Error, case: &str) {
    assert!(
        matches!(error, Error::BackendUnavailable { backend_id } if backend_id == "boat"),
        "{case}: {error:?}"
    );
}

pub(super) fn assert_redacted(error: &Error) {
    let messages = format!("{error} {error:?}");
    for secret in [HELPER, "/usr/bin/python3", PRIVATE_STDOUT, PRIVATE_STDERR] {
        assert!(
            !messages.contains(secret),
            "screen error exposed {secret}: {messages}"
        );
    }
}

async fn ensure(fixture: &Fixture) -> Result<ScreenStackOutcome> {
    fixture
        .backend
        .ensure_screen_stack(BackendEnsureScreenStackRequest {
            sandbox_provider_ref: ProviderRef::new(CAPTURE_SOURCE),
        })
        .await
}

fn ready(dynamic_resize: bool) -> ScreenStackOutcome {
    ScreenStackOutcome::Ready {
        capabilities: ScreenStackCapabilities { dynamic_resize },
    }
}
