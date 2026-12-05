//! A cancelled caller can discover a child until the bounded cleanup cutoff.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{StreamExt, stream};
use sandbox_interface::{BackendStreamProcessRequest, ProviderRef, SandboxProcesses};
use serde_json::{Value, json};
use tokio::{
    sync::{Notify, mpsc},
    time::{advance, timeout},
};
use unimock::{MockFn, Unimock, matching};

use crate::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
    control::api::InstaboxControlApiMock,
    error::Result,
    transport::runtime::{InstaboxByteStream, InstaboxRuntimeTransportMock},
};

const ID: &str = "m_abcdefghijklmnopqrstuvwxyz";

#[derive(Default)]
struct Recorded {
    attempt: String,
    offset: u64,
    actions: Vec<String>,
}

struct Fixture {
    backend: InstaboxSandboxBackend,
    recorded: Arc<Mutex<Recorded>>,
    input: mpsc::Sender<Result<Vec<u8>>>,
    released: Arc<Notify>,
    killed: Arc<Notify>,
}

impl Fixture {
    fn new() -> Self {
        let recorded = Arc::new(Mutex::new(Recorded::default()));
        let released = Arc::new(Notify::new());
        let killed = Arc::new(Notify::new());
        let (input, receiver) = mpsc::channel(1);
        let receiver = Arc::new(Mutex::new(Some(receiver)));
        let state = recorded.clone();
        let release_signal = released.clone();
        let kill_signal = killed.clone();
        let attach_state = recorded.clone();
        let runtime = Unimock::new((
            InstaboxRuntimeTransportMock::exec
                .each_call(matching!(_, _))
                .answers_arc(Arc::new(move |_, request, _| {
                    let mut state = state.lock().unwrap();
                    if let Some(stdin) = request.command.stdin() {
                        let bundle: Value = serde_json::from_slice(&STANDARD.decode(stdin).unwrap()).unwrap();
                        state.attempt = bundle["attempt"].as_str().unwrap().to_owned();
                    } else {
                        let action = request.command.cmd().split_whitespace().last().unwrap();
                        state.actions.push(action.to_owned());
                        match action {
                            "release" => release_signal.notify_one(),
                            "terminate" => kill_signal.notify_one(),
                            _ => (),
                        }
                    }
                    Ok(br#"{"stdout":"","stderr":"","exitCode":0,"timedOut":false,"truncated":false}"#.to_vec())
                })),
            InstaboxRuntimeTransportMock::stream
                .some_call(matching!(_))
                .answers_arc(Arc::new(move |_, _| {
                    let initial = {
                        let mut state = attach_state.lock().unwrap();
                        let hello = child(&state.attempt, "hello", json!({}));
                        state.offset = hello.len() as u64;
                        attach(&state.attempt, 0, &hello)
                    };
                    let receiver = receiver.lock().unwrap().take().unwrap();
                    let messages = stream::unfold(receiver, |mut receiver| async move {
                        receiver.recv().await.map(|bytes| (bytes, receiver))
                    });
                    let stream = stream::iter([Ok(initial)]).chain(messages);
                    Ok(InstaboxByteStream::new(Box::pin(stream)))
                })),
        ));
        let control = Unimock::new(
            InstaboxControlApiMock::get_machine
                .some_call(matching!(_))
                .returns(Ok(serde_json::from_value(json!({
                    "id":ID,"name":"fixture","state":"running","metadata":{},
                    "runtime":{"ready":true},"guestUser":"user","vault":false,
                    "spec":{"vcpus":4,"memMiB":8192,"persistentDiskGiB":20}
                }))
                .unwrap())),
        );
        let config = InstaboxAdapterConfig::new(
            "fixture",
            "placeholder-key",
            BTreeMap::from([(
                "general".to_owned(),
                InstaboxProfile {
                    size: InstaboxSize::new(4, 8192).unwrap(),
                    allow_public_egress: true,
                    denied_destinations: Vec::new(),
                },
            )]),
            InstaboxRuntimeConventions::new("fixture-template").unwrap(),
        )
        .unwrap();
        Self {
            backend: InstaboxSandboxBackend::with_runtime_transport(
                config,
                Arc::new(control),
                Arc::new(runtime),
            ),
            recorded,
            input,
            released,
            killed,
        }
    }

    async fn release_and_drop(&self, seconds: u64) {
        let mut events = self
            .backend
            .stream_process(BackendStreamProcessRequest {
                sandbox_provider_ref: ProviderRef::new(ID),
                command: "/bin/true".to_owned(),
                args: Vec::new(),
                cwd: None,
                envs: BTreeMap::new(),
                stdout_limit: 128,
                stderr_limit: 128,
                deadline: Duration::from_secs(seconds),
                idle_timeout: Duration::from_secs(1),
            })
            .await
            .unwrap();
        let pending = tokio::spawn(async move { events.next().await });
        self.released.notified().await;
        pending.abort();
        let _ = pending.await;
        tokio::task::yield_now().await;
    }

    async fn send_started(&self) {
        let frame = {
            let state = self.recorded.lock().unwrap();
            let started = child(&state.attempt, "started", json!({"pid":123}));
            attach(&state.attempt, state.offset, &started)
        };
        self.input.send(Ok(frame)).await.unwrap();
    }
}

fn child(attempt: &str, kind: &str, fields: Value) -> Vec<u8> {
    let mut event = json!({"version":1,"attempt":attempt,"kind":kind});
    event
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    format!("{event}\n").into_bytes()
}

fn attach(attempt: &str, offset: u64, bytes: &[u8]) -> Vec<u8> {
    let frame = json!({"version":1,"attempt":attempt,"kind":"data","offset":offset,"data":STANDARD.encode(bytes)});
    format!(
        "event: stdout\ndata: {}\n\n",
        json!({"data":format!("{frame}\n")})
    )
    .into_bytes()
}

#[tokio::test(start_paused = true)]
async fn drop_discovers_and_terminates_a_late_pid_after_the_idle_cutoff() {
    let fixture = Fixture::new();
    fixture.release_and_drop(10).await;
    advance(Duration::from_secs(2)).await;
    fixture.send_started().await;
    timeout(Duration::from_secs(1), fixture.killed.notified())
        .await
        .unwrap();
    assert_eq!(
        fixture
            .recorded
            .lock()
            .unwrap()
            .actions
            .iter()
            .filter(|a| *a == "terminate")
            .count(),
        1
    );
}

#[tokio::test(start_paused = true)]
async fn drop_without_pid_closes_at_three_seconds_or_the_absolute_deadline_without_kill() {
    for (deadline, cutoff_ms) in [(10, 3000), (2, 2000)] {
        let fixture = Fixture::new();
        fixture.release_and_drop(deadline).await;
        advance(Duration::from_millis(cutoff_ms - 1)).await;
        assert!(!fixture.input.is_closed());
        advance(Duration::from_millis(1)).await;
        timeout(Duration::from_nanos(1), fixture.input.closed())
            .await
            .unwrap();
        assert_eq!(
            fixture.recorded.lock().unwrap().actions,
            ["detached", "release"]
        );
    }
}
