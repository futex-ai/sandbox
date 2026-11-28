//! Runtime access checks through the production Boat clients and local HTTPS.

use std::time::Duration;

use futures_util::{StreamExt, future};
use sandbox_boat::{BoatRuntimeConventions, BoatSandboxBackend};
use sandbox_interface::{
    BackendReadOnlyExecRequest, BackendRunProcessRequest, BackendStreamProcessRequest, Error,
    Result, SandboxFiles, SandboxProcesses, SandboxState,
};
use serde_json::{Value, json};

use super::{
    runtime_file_tests::{read, write},
    runtime_tests::request,
    support::{
        fixture::Fixture,
        state::{CAPTURE_SOURCE, sandbox},
        wire::CapturedRequest,
    },
};

#[tokio::test]
async fn one_shot_and_unknown_lifetime_access_sends_no_patch_or_resume() {
    let fixture = Fixture::start().await;
    put_sandbox(
        &fixture,
        sandbox(
            CAPTURE_SOURCE,
            json!({"sandbox.version":"1", "sandbox.lifetime":"one_shot", "sandbox.ttl":"21600"}),
            false,
        ),
    );
    for call in runtime_calls(Duration::from_secs(60)) {
        let before = fixture.captured().len();
        call.execute(&fixture.backend).await.unwrap();
        assert_access(&fixture.captured()[before..], None);
    }

    for labels in [
        json!({}),
        json!({"sandbox.version":"1", "sandbox.lifetime":"unrecognized"}),
        json!({"sandbox.version":"1", "sandbox.lifetime":"idle_auto_pause", "sandbox.ttl":"900"}),
    ] {
        put_sandbox(&fixture, sandbox(CAPTURE_SOURCE, labels, true));
        let before = fixture.captured().len();
        Call::Exec.execute(&fixture.backend).await.unwrap();
        assert_access(&fixture.captured()[before..], None);
    }
}

#[tokio::test]
async fn stopped_or_stopping_sandboxes_refuse_runtime_before_exec() {
    let fixture = Fixture::start().await;
    for (state, stop, expected) in [
        ("archived", Value::Null, SandboxState::Paused),
        ("archiving", Value::Null, SandboxState::Destroying),
        (
            "running",
            json!({"status":"pending"}),
            SandboxState::Destroying,
        ),
        (
            "running",
            json!({"status":"failing"}),
            SandboxState::Destroying,
        ),
    ] {
        let mut row = idle_sandbox();
        row["state"] = json!(state);
        row["stop"] = stop;
        put_sandbox(&fixture, row);
        for call in runtime_calls(Duration::from_secs(60)) {
            let before = fixture.captured().len();
            let result = call.execute(&fixture.backend).await;
            assert!(
                matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
                "{call:?} on {state}: {result:?}"
            );
            let requests = fixture.captured();
            assert_eq!(requests.len(), before + 1);
            assert_eq!(requests[before].method, "GET");
            assert_eq!(requests[before].path, sandbox_path());
        }
    }
}

#[tokio::test]
async fn running_idle_auto_pause_updates_once_per_call_and_rounds_the_stream_deadline_up() {
    let conventions = BoatRuntimeConventions::default()
        .with_idle_timeout_seconds(20)
        .unwrap();
    let fixture = Fixture::start_with_conventions(conventions).await;
    put_sandbox(&fixture, idle_sandbox());
    for call in runtime_calls(Duration::from_secs(12)) {
        let before = fixture.captured().len();
        call.execute(&fixture.backend).await.unwrap();
        assert_access(&fixture.captured()[before..], Some(20));
    }

    let before = fixture.captured().len();
    Call::Stream(Duration::from_millis(24_500))
        .execute(&fixture.backend)
        .await
        .unwrap();
    assert_access(&fixture.captured()[before..], Some(25));
}

fn assert_access(requests: &[CapturedRequest], ttl: Option<u32>) {
    let sandbox = sandbox_path();
    let mut expected = vec![("GET", sandbox.as_str())];
    expected.extend(ttl.map(|_| ("PATCH", sandbox.as_str())));
    let (access, runtime) = requests.split_at(expected.len());
    assert_eq!(
        access
            .iter()
            .map(|request| (request.method.as_str(), request.path.as_str()))
            .collect::<Vec<_>>(),
        expected,
    );
    assert_eq!(
        access.get(1).map(|request| &request.body),
        ttl.map(|ttl| json!({"ttlSeconds":ttl})).as_ref()
    );
    assert_eq!(runtime[0].method, "POST");
    assert_eq!(runtime[0].path, format!("{sandbox}/commands"));
    assert!(runtime.iter().all(|request| {
        request.method != "PATCH" && request.path != sandbox && !request.path.ends_with("/resume")
    }));
}

pub(super) fn sandbox_path() -> String {
    format!("/api/v1/sandboxes/{CAPTURE_SOURCE}")
}

pub(super) fn idle_sandbox() -> Value {
    sandbox(
        CAPTURE_SOURCE,
        json!({"sandbox.version":"1", "sandbox.lifetime":"idle_auto_pause"}),
        true,
    )
}

pub(super) fn put_sandbox(fixture: &Fixture, row: Value) {
    fixture
        .state
        .lock()
        .unwrap()
        .sandboxes
        .insert(CAPTURE_SOURCE.to_owned(), row);
}

#[derive(Debug)]
enum Call {
    Run,
    Stream(Duration),
    Exec,
    Write,
    Read,
}

fn runtime_calls(stream_deadline: Duration) -> [Call; 5] {
    [
        Call::Run,
        Call::Stream(stream_deadline),
        Call::Exec,
        Call::Write,
        Call::Read,
    ]
}

impl Call {
    async fn execute(&self, backend: &BoatSandboxBackend) -> Result<()> {
        let process = request();
        match *self {
            Self::Run => {
                backend
                    .run_process(BackendRunProcessRequest {
                        sandbox_provider_ref: process.sandbox_provider_ref,
                        command: process.command,
                        args: process.args,
                        cwd: process.cwd,
                        envs: process.envs,
                        stdout_limit: process.stdout_limit,
                        stderr_limit: process.stderr_limit,
                        deadline: process.deadline,
                    })
                    .await?;
            }
            Self::Stream(deadline) => {
                backend
                    .stream_process(BackendStreamProcessRequest {
                        deadline,
                        idle_timeout: process.idle_timeout.min(deadline),
                        ..process
                    })
                    .await?
                    .for_each(|_| future::ready(()))
                    .await;
            }
            Self::Exec => {
                backend
                    .read_only_exec(BackendReadOnlyExecRequest {
                        sandbox_provider_ref: process.sandbox_provider_ref,
                        cwd: process.cwd.unwrap(),
                        executable: process.command,
                        args: process.args,
                        output_limit: process.stdout_limit,
                        timeout: process.deadline,
                    })
                    .await?;
            }
            Self::Write => backend.write_file(write(b"gate check".to_vec())).await?,
            Self::Read => {
                backend.read_file(read(16, 0)).await?;
            }
        }
        Ok(())
    }
}
