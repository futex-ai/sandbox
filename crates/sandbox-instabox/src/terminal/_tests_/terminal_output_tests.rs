//! A raced empty export polls the record again on a paused clock.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::poll;
use sandbox_interface::{BackendOutputRequest, ProviderRef, SandboxTerminals, TerminalState};
use sandbox_runtime_assets::trusted_runtime::staged::digest;
use serde_json::json;
use tokio::time::advance;
use unimock::{MockFn, Unimock, matching};

use crate::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize, control::api::InstaboxControlApiMock,
    transport::runtime::InstaboxRuntimeTransportMock,
};

const MACHINE: &str = "m_abcdefghijklmnopqrstuvwxyz";
const ID: &str = "00000000-0000-0000-0000-000000000001";
const BOOT: &str = "00000000-0000-0000-0000-000000000002";
const OUTPUT: &[u8] = b"ready output";

#[tokio::test(start_paused = true)]
async fn terminal_output_checks_again_when_an_empty_export_races_transcript_growth() {
    let (backend, trace) = fixture();
    let read = backend.read_terminal(BackendOutputRequest {
        sandbox_provider_ref: ProviderRef::new(MACHINE),
        terminal_provider_ref: ProviderRef::new(format!("instabox-pty-v1:{ID}:42:12345:{BOOT}")),
        provider_log_path: format!("/data/.sandbox-instabox/terminals/{ID}.log"),
        provider_log_limit: 8192,
        wait: Duration::from_secs(2),
        offset: 0,
        max_bytes: 4096,
    });
    tokio::pin!(read);
    assert!(poll!(read.as_mut()).is_pending());
    assert_eq!(*trace.lock().unwrap(), ["identity", "read"]);
    advance(Duration::from_millis(249)).await;
    assert!(poll!(read.as_mut()).is_pending());
    assert_eq!(*trace.lock().unwrap(), ["identity", "read"]);
    advance(Duration::from_millis(1)).await;

    let outcome = poll!(read.as_mut());
    assert!(outcome.is_ready());
    let std::task::Poll::Ready(Ok(output)) = outcome else {
        panic!("terminal output failed after the transcript grew");
    };
    assert_eq!(output.bytes, OUTPUT);
    assert_eq!(output.state, TerminalState::Ready);
    assert_eq!(
        *trace.lock().unwrap(),
        ["identity", "read", "identity", "read"]
    );
}

fn fixture() -> (InstaboxSandboxBackend, Arc<Mutex<Vec<&'static str>>>) {
    let trace = Arc::new(Mutex::new(Vec::new()));
    let commands = trace.clone();
    let runtime = Unimock::new((
        InstaboxRuntimeTransportMock::exec
            .each_call(matching!(_, _))
            .answers_arc(Arc::new(move |_, request, _| {
                Ok(reply(request.command.cmd(), &mut commands.lock().unwrap()))
            })),
        InstaboxRuntimeTransportMock::download
            .each_call(matching!(_))
            .answers(&|_, _| Ok(OUTPUT.to_vec())),
    ))
    .no_verify_in_drop();
    let machine = serde_json::from_value(json!({
        "id": MACHINE, "name": "fixture", "state": "running", "metadata": {},
        "runtime": {"ready": true}, "guestUser": "user", "vault": false,
        "spec": {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20}
    }))
    .unwrap();
    let control = Unimock::new(
        InstaboxControlApiMock::get_machine
            .some_call(matching!(_))
            .returns(Ok(machine)),
    );
    let config = InstaboxAdapterConfig::new(
        "fixture",
        "fixture-key",
        [(
            "general".to_owned(),
            InstaboxProfile {
                size: InstaboxSize::new(4, 8192).unwrap(),
                allow_public_egress: true,
                denied_destinations: Vec::new(),
            },
        )]
        .into(),
        InstaboxRuntimeConventions::new("fixture-template").unwrap(),
    )
    .unwrap();
    (
        InstaboxSandboxBackend::with_runtime_transport(
            config,
            Arc::new(control),
            Arc::new(runtime),
        ),
        trace,
    )
}

fn reply(command: &str, trace: &mut Vec<&'static str>) -> Vec<u8> {
    let stdout = if command.contains(" terminal-identity ") {
        trace.push("identity");
        json!({
            "schema": "sandbox-instabox-terminal-identity-v1", "terminal_id": ID,
            "operation_id": BOOT, "boot_id": BOOT, "pid": 42, "start": "12345",
            "tag": format!("sandbox-terminal-{ID}"), "state": "ready",
        })
        .to_string()
    } else if command.ends_with(" read") {
        let bytes = if trace.contains(&"read") { OUTPUT } else { b"" };
        trace.push("read");
        let sizes = if bytes.is_empty() {
            vec![]
        } else {
            vec![bytes.len()]
        };
        json!({
            "version": 1, "attempt": command.rsplit(' ').nth(2).unwrap(),
            "total_size": bytes.len(), "sizes": sizes, "digest": digest(bytes),
        })
        .to_string()
    } else {
        String::new()
    };
    serde_json::to_vec(&json!({
        "stdout": stdout, "stderr": "", "exitCode": 0, "timedOut": false, "truncated": false,
    }))
    .unwrap()
}
