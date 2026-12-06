//! Process conformance and exact workload data over verified InstaBox HTTPS.

use std::{collections::BTreeMap, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use sandbox_interface::{
    BackendReadOnlyExecRequest, BackendRunProcessRequest, BackendStreamProcessRequest, Error,
    ProcessStreamEvent, ProcessStreamOutcome, ProviderRef, SandboxProcesses, conformance,
};
use serde_json::{Value, json};

use super::support::{
    fixture::Fixture, runtime_frames::WORKLOAD_PID, state::MACHINE_ID, wire::Reply,
};

pub(super) fn request() -> BackendStreamProcessRequest {
    BackendStreamProcessRequest {
        sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
        command: "/private/caller/executable".to_owned(),
        args: vec!["private argument '\n with \\ and $()".to_owned()],
        cwd: Some("/private/caller/directory".to_owned()),
        envs: BTreeMap::from([("EXACT".to_owned(), "private environment".to_owned())]),
        stdout_limit: 4096,
        stderr_limit: 4096,
        deadline: Duration::from_secs(60),
        idle_timeout: Duration::from_secs(30),
    }
}

fn process_manifest(request: &BackendStreamProcessRequest) -> Value {
    json!({
        "operation": "process",
        "command": request.command,
        "args": request.args,
        "cwd": request.cwd,
        "envs": request.envs,
        "timeout_ms": request.deadline.as_millis(),
    })
}

fn assert_manifests(fixture: &Fixture, expected: &[Value]) {
    fixture.runtime(|state| assert_eq!(state.manifests, expected));
}

#[tokio::test]
async fn exercise_processes_passes_on_the_local_tls_fake() {
    let fixture = Fixture::start().await;
    conformance::exercise_processes(&fixture.backend(), ProviderRef::new(MACHINE_ID))
        .await
        .unwrap();
    assert_eq!(
        fixture.runtime(|state| state.actions.clone()),
        [
            "bootstrap",
            "supervise",
            "attach",
            "release",
            "ack",
            "clean",
            "bootstrap",
            "supervise",
            "attach",
            "release",
            "ack",
            "clean",
        ]
    );
}

#[tokio::test]
async fn streaming_reports_the_workload_pid_and_exact_binary_channels_before_exit() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| {
        state.stdout = b"\0\xffstdout".to_vec();
        state.stderr = b"\xfestderr\r\n".to_vec();
        state.exit_code = 7;
    });
    let events = fixture
        .backend()
        .stream_process(request())
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events,
        [
            ProcessStreamEvent::Started { pid: WORKLOAD_PID },
            ProcessStreamEvent::Stdout(b"\0\xffstdout".to_vec()),
            ProcessStreamEvent::Stderr(b"\xfestderr\r\n".to_vec()),
            ProcessStreamEvent::Exited {
                exit_code: 7,
                exited: true
            },
            ProcessStreamEvent::Outcome(ProcessStreamOutcome::Completed),
        ]
    );
    fixture.runtime(|state| {
        state.exit_code = 15;
        state.exited = false;
    });
    let signal = fixture
        .backend()
        .stream_process(request())
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        signal[3],
        ProcessStreamEvent::Exited {
            exit_code: 15,
            exited: false
        }
    );
    assert_eq!(
        signal[4],
        ProcessStreamEvent::Outcome(ProcessStreamOutcome::Completed)
    );
}

#[tokio::test]
async fn bootstrap_sends_one_bounded_command_and_keeps_caller_data_on_stdin() {
    let fixture = Fixture::start().await;
    let request = request();
    let manifest = process_manifest(&request);
    let events = fixture
        .backend()
        .stream_process(request)
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::Completed
        ))
    );
    let captured = fixture.captured();
    let requests = captured
        .iter()
        .filter(|r| r.path.ends_with("/exec"))
        .collect::<Vec<_>>();
    let bootstrap = requests
        .iter()
        .filter(|request| request.body["stdin"].is_string())
        .collect::<Vec<_>>();
    assert_eq!(bootstrap.len(), 1);
    let body = &bootstrap[0].body;
    assert_eq!(
        serde_json::from_slice::<Value>(&bootstrap[0].raw_body).unwrap(),
        *body
    );
    let command = body["cmd"].as_str().unwrap();
    assert!(command.contains(
        " < /dev/null && (set -C < /dev/null; umask 077 < /dev/null; /usr/bin/base64 -d > '"
    ));
    assert!(command.contains("/bundle.json') && /usr/bin/sudo"));
    assert!(command.contains(" boundary_entry "));
    assert!(command.ends_with(" < /dev/null"));
    let stdin = body["stdin"].as_str().unwrap();
    let bytes = STANDARD.decode(stdin).unwrap();
    let bundle: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(bundle["manifest"], manifest);
    assert_manifests(&fixture, &[manifest]);
    for request in requests {
        let command = request.body["cmd"].as_str().unwrap();
        assert!(command.len() <= 65_536);
        assert_eq!(request.body["noHistory"], true);
        assert!(command.starts_with("/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S "));
        assert!(!command.contains("/private/caller"));
        assert!(!command.contains("private argument"));
        assert!(!command.contains("private environment"));
        assert!(!command.contains("EXACT"));
        assert!(request.body.get("cwd").is_none());
        assert!(request.body.get("envs").is_none());
    }
}

#[tokio::test]
async fn boundary_refusal_abandons_the_attempt_before_any_caller_work() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| state.boundary_exit = 60);
    assert!(matches!(
        fixture.backend().stream_process(request()).await,
        Err(Error::Internal(_))
    ));
    assert_eq!(
        fixture.runtime(|state| state.actions.clone()),
        ["bootstrap", "abandon"]
    );
    let execs = fixture.captured();
    let abandon = execs.last().unwrap();
    assert_eq!(abandon.body["timeoutSeconds"], 5);
    assert_eq!(abandon.body["noHistory"], true);
}

#[tokio::test]
async fn unexpected_login_profile_output_fails_before_the_supervisor_can_start() {
    for channel in ["stdout", "stderr"] {
        let fixture = Fixture::start().await;
        let mut output = json!({
            "stdout":"","stderr":"","exitCode":0,"timedOut":false,"truncated":false
        });
        output[channel] = json!("unexpected login profile text");
        fixture.replace_post_reply(
            &format!("/v1/machines/{MACHINE_ID}/exec"),
            Reply::json(200, output),
        );
        assert!(matches!(
            fixture.backend().stream_process(request()).await,
            Err(Error::BackendUnavailable { .. })
        ));
        assert_eq!(
            fixture.runtime(|state| state.actions.clone()),
            ["bootstrap", "abandon"]
        );
    }
}

#[tokio::test]
async fn collected_uses_sse_and_stateless_preserves_combined_channel_order() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| {
        state.stdout = vec![b'x'; 1024 * 1024 + 17];
        state.stderr.clear();
    });
    let backend = fixture.backend();
    let request = request();
    let collected_manifest = process_manifest(&request);
    let collected = backend
        .run_process(BackendRunProcessRequest {
            sandbox_provider_ref: request.sandbox_provider_ref,
            command: request.command,
            args: request.args,
            cwd: request.cwd,
            envs: request.envs,
            stdout_limit: 2 * 1024 * 1024,
            stderr_limit: 0,
            deadline: request.deadline,
        })
        .await
        .unwrap();
    assert_eq!(collected.stdout, vec![b'x'; 1024 * 1024 + 17]);
    assert_eq!(collected.exit_code, Some(0));
    assert!(collected.exited);
    fixture.runtime(|state| {
        state.stdout = b"one".to_vec();
        state.stderr = b"two".to_vec();
    });
    let read_only = |output_limit| BackendReadOnlyExecRequest {
        sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
        cwd: "/workspace/read-only".to_owned(),
        executable: "/bin/echo".to_owned(),
        args: vec!["read-only argument".to_owned()],
        output_limit,
        timeout: Duration::from_secs(30),
    };
    let output = backend.read_only_exec(read_only(6)).await.unwrap();
    assert_eq!(output.bytes, b"onetwo");
    assert_eq!(output.exit_code, 0);
    assert!(matches!(
        backend.read_only_exec(read_only(5)).await,
        Err(Error::ReadOnlyOutputTooLarge)
    ));
    let read_only_manifest = json!({
        "operation": "process",
        "command": "/bin/echo",
        "args": ["read-only argument"],
        "cwd": "/workspace/read-only",
        "envs": {},
        "timeout_ms": 30000,
    });
    assert_manifests(
        &fixture,
        &[
            collected_manifest,
            read_only_manifest.clone(),
            read_only_manifest,
        ],
    );
}
