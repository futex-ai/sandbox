//! Machine reads and exact runtime requests observed by scrub tests.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use unimock::{MockFn, Unimock, matching};

use crate::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
    control::{api::InstaboxControlApiMock, machine::Machine},
    error::{Error, Result},
    transport::{
        runtime::{InstaboxRuntimeTransportMock, RuntimeRequest},
        runtime_route::RuntimeRoute,
    },
};

/// Image source used by the control and runtime mocks.
pub(super) const MACHINE: &str = "m_abcdefghijklmnopqrstuvwxyz";
/// Synthetic provider output that errors must keep private.
pub(super) const SECRET: &str = "private-provider-output";
/// Total time available for cleanup and measurement.
pub(super) const BUDGET: Duration = Duration::from_secs(300);
/// Expected loader entries and their successful stdout, in dispatch order.
pub(super) const STEPS: [(&str, &str); 7] = [
    ("image_scrub_entry", "__SANDBOX_IMAGE_SCRUBBED__"),
    ("image_quiesce_entry", "__SANDBOX_IMAGE_QUIESCED__"),
    (
        "image_port_tokens_entry",
        "__SANDBOX_IMAGE_PORT_TOKENS_REMOVED__",
    ),
    (
        "image_port_agent_entry",
        "__SANDBOX_IMAGE_PORT_AGENT_PRIVATE__",
    ),
    ("image_swap_entry", "__SANDBOX_IMAGE_SWAP_ZEROED__"),
    ("image_staging_entry", "__SANDBOX_IMAGE_STAGING_CLEANED__"),
    ("image_measure", "__SANDBOX_IMAGE_SIZE__=4294967319"),
];

/// One captured helper exec.
pub(super) struct Execution {
    /// Request passed to the runtime transport.
    pub(super) request: RuntimeRequest,
    response_limit: usize,
    /// Loader entry named by the exec.
    pub(super) entry: String,
    /// Exact decoded arguments passed to the entry.
    pub(super) arguments: Vec<String>,
}

/// Ordered operations on the injected control and runtime clients.
pub(super) enum Call {
    /// Read of the machine by ID.
    Read(String),
    /// Dispatch of a helper to the runtime.
    Exec(Execution),
}

type ScriptedReply = (&'static str, Result<Vec<u8>>);

/// Creates a backend with optional helper and machine-read faults.
pub(super) fn fixture(
    scripted: Option<ScriptedReply>,
    unavailable_after: Option<usize>,
) -> (InstaboxSandboxBackend, Arc<Mutex<Vec<Call>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let control = control(calls.clone(), unavailable_after);
    let runtime = mock_runtime(calls.clone(), scripted);
    (
        InstaboxSandboxBackend::with_runtime_transport(
            config(),
            Arc::new(control),
            Arc::new(runtime),
        ),
        calls,
    )
}

/// Records each exec and returns its acknowledgment or the configured override.
pub(super) fn mock_runtime(
    calls: Arc<Mutex<Vec<Call>>>,
    scripted: Option<ScriptedReply>,
) -> Unimock {
    let scripted = Mutex::new(scripted);
    Unimock::new(
        InstaboxRuntimeTransportMock::exec
            .each_call(matching!(_, _))
            .answers_arc(Arc::new(move |_, request, response_limit| {
                let (entry, arguments) = decode_command(request.command.cmd());
                calls.lock().unwrap().push(Call::Exec(Execution {
                    request,
                    response_limit,
                    entry: entry.clone(),
                    arguments,
                }));
                let mut scripted = scripted.lock().unwrap();
                if scripted.as_ref().is_some_and(|(step, _)| *step == entry) {
                    return scripted.take().unwrap().1;
                }
                STEPS
                    .iter()
                    .find(|(step, _)| *step == entry)
                    .map(|(_, ack)| encode(reply(ack)))
                    .ok_or(Error::InvalidRequest)
            })),
    )
}

/// Records reads and optionally fails after the given number of successful reads.
pub(super) fn control(calls: Arc<Mutex<Vec<Call>>>, unavailable_after: Option<usize>) -> Unimock {
    let machine: Machine = serde_json::from_value(json!({
        "id": MACHINE, "name": "fixture-machine", "state": "running",
        "runtime": {"ready": true}, "metadata": {"sandbox.lifetime": "idle_auto_pause"},
        "vault": false, "spec": {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
        "guestUser": "fixture-controller",
    }))
    .unwrap();
    let reads = AtomicUsize::new(0);
    Unimock::new(
        InstaboxControlApiMock::get_machine
            .each_call(matching!(_))
            .answers_arc(Arc::new(move |_, id| {
                calls.lock().unwrap().push(Call::Read(id.to_owned()));
                if unavailable_after == Some(reads.fetch_add(1, Ordering::Relaxed)) {
                    Err(Error::Unavailable)
                } else {
                    Ok(machine.clone())
                }
            })),
    )
}

/// Configures non-default process names so the scrub must read its conventions.
pub(super) fn config() -> InstaboxAdapterConfig {
    let conventions = InstaboxRuntimeConventions::new("fixture-template")
        .unwrap()
        .with_image_process_names("image-helper_v2", "image.agent-v2")
        .unwrap();
    InstaboxAdapterConfig::new(
        "fixture-backend",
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
        conventions,
    )
    .unwrap()
}

/// Constructs the normal JSON exec reply before any injected fault.
pub(super) fn reply(stdout: &str) -> Value {
    json!({"stdout": stdout, "stderr": "", "exitCode": 0, "timedOut": false, "truncated": false})
}

/// Serializes an exec reply for the transport mock.
pub(super) fn encode(reply: Value) -> Vec<u8> {
    serde_json::to_vec(&reply).unwrap()
}

/// Checks exact gate and exec order, target, and transport bounds.
pub(super) fn assert_calls(calls: &[Call], count: usize) -> Vec<&Execution> {
    assert_eq!(
        calls.len(),
        count * 2,
        "one gate read before every helper exec"
    );
    calls
        .chunks_exact(2)
        .zip(STEPS)
        .map(|(pair, (entry, _))| {
            let [Call::Read(id), Call::Exec(exec)] = pair else {
                panic!("expected a gate read before {entry}");
            };
            let RuntimeRoute::Exec(machine) = &exec.request.route;
            assert_eq!(id, MACHINE);
            assert_eq!(machine, MACHINE);
            assert_eq!(exec.entry, entry);
            assert_eq!(exec.response_limit, 65_536);
            assert_eq!(exec.request.command.stdin(), None);
            exec
        })
        .collect()
}

/// Checks the helper source and decodes its entry and arguments.
pub(super) fn decode_command(command: &str) -> (String, Vec<String>) {
    let mut words = command.split_once("' ").unwrap().1.split_ascii_whitespace();
    let source = STANDARD.decode(words.next().unwrap()).unwrap();
    assert_eq!(
        source,
        InstaboxSandboxBackend::image_helper_source().as_bytes()
    );
    let entry = words.next().unwrap().to_owned();
    let arguments = words
        .map(|word| String::from_utf8(STANDARD.decode(word.trim_matches('\'')).unwrap()).unwrap())
        .collect();
    (entry, arguments)
}
