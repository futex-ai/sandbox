//! Injected SSE delivery with a receipt signal and a gated release reply.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{StreamExt, stream};
use sandbox_interface::{
    BackendStreamProcessRequest, ProcessEventStream, ProviderRef, SandboxProcesses,
};
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};
use unimock::{MockFn, Unimock, matching};

use crate::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
    control::api::InstaboxControlApiMock,
    error::{Error, Result},
    transport::{
        runtime::{
            InstaboxByteStream, InstaboxRuntimeTransport, InstaboxRuntimeTransportMock,
            RuntimeRequest,
        },
        runtime_files::{ChunkDownload, StagedUpload},
    },
};

const ID: &str = "m_abcdefghijklmnopqrstuvwxyz";
const EXEC_OK: &[u8] =
    br#"{"stdout":"","stderr":"","exitCode":0,"timedOut":false,"truncated":false}"#;

#[derive(Default)]
struct Recorded {
    attempt: String,
    offset: u64,
    actions: Vec<String>,
}

pub(super) struct ReleaseReply {
    pub(super) resume: Notify,
    pub(super) replied: Notify,
    pub(super) fail: bool,
}

struct Transport {
    mock: Unimock,
    release: Option<Arc<ReleaseReply>>,
}

#[async_trait]
impl InstaboxRuntimeTransport for Transport {
    async fn exec(&self, request: RuntimeRequest, limit: usize) -> Result<Vec<u8>> {
        let releasing = request.command.cmd().ends_with(" release");
        let result = self.mock.exec(request, limit).await;
        if releasing && let Some(release) = &self.release {
            release.resume.notified().await;
            release.replied.notify_one();
            if release.fail {
                return Err(Error::DeliveryAmbiguous);
            }
        }
        result
    }

    async fn stream(&self, request: RuntimeRequest) -> Result<InstaboxByteStream> {
        self.mock.stream(request).await
    }

    async fn upload(&self, request: StagedUpload) -> Result<()> {
        self.mock.upload(request).await
    }

    async fn download(&self, request: ChunkDownload) -> Result<Vec<u8>> {
        self.mock.download(request).await
    }
}

pub(super) struct Fixture {
    backend: InstaboxSandboxBackend,
    recorded: Arc<Mutex<Recorded>>,
    attachments: mpsc::UnboundedReceiver<Feed>,
    pub(super) released: Arc<Notify>,
    pub(super) cleaned: Arc<Notify>,
}

pub(super) struct Feed {
    pub(super) input: mpsc::Sender<Vec<u8>>,
    pub(super) consumed: Arc<Notify>,
}

impl Fixture {
    pub(super) fn new(release_reply: Option<Arc<ReleaseReply>>) -> Self {
        let recorded = Arc::new(Mutex::new(Recorded::default()));
        let released = Arc::new(Notify::new());
        let cleaned = Arc::new(Notify::new());
        let (opened, attachments) = mpsc::unbounded_channel();
        let state = recorded.clone();
        let attach_state = recorded.clone();
        let release_signal = released.clone();
        let clean_signal = cleaned.clone();
        let mock = Unimock::new((
            InstaboxRuntimeTransportMock::exec
                .each_call(matching!(_, _))
                .answers_arc(Arc::new(move |_, request, _| {
                    let mut state = state.lock().unwrap();
                    if let Some(stdin) = request.command.stdin() {
                        let bundle: Value =
                            serde_json::from_slice(&STANDARD.decode(stdin).unwrap()).unwrap();
                        state.attempt = bundle["attempt"].as_str().unwrap().to_owned();
                    } else {
                        let action = request.command.cmd().split_whitespace().last().unwrap();
                        state.actions.push(action.to_owned());
                        match action {
                            "release" => release_signal.notify_one(),
                            "clean" => clean_signal.notify_one(),
                            _ => (),
                        }
                    }
                    Ok(EXEC_OK.to_vec())
                })),
            InstaboxRuntimeTransportMock::stream
                .each_call(matching!(_))
                .answers_arc(Arc::new(move |_, request| {
                    let mut state = attach_state.lock().unwrap();
                    let offset = state.offset;
                    let argument = request.command.cmd().split_whitespace().last().unwrap();
                    assert!(
                        argument
                            .trim_matches('\'')
                            .starts_with(&format!("{offset}:"))
                    );
                    let initial = (offset == 0).then(|| state.frame("hello", json!({})));
                    let (input, receiver) = mpsc::channel(1);
                    let consumed = Arc::new(Notify::new());
                    let delivered = consumed.clone();
                    opened.send(Feed { input, consumed }).ok().unwrap();
                    let tail = stream::unfold(
                        (receiver, delivered, false),
                        |(mut receiver, delivered, previous)| async move {
                            if previous {
                                delivered.notify_one();
                            }
                            receiver
                                .recv()
                                .await
                                .map(|bytes| (Ok(bytes), (receiver, delivered, true)))
                        },
                    );
                    Ok(InstaboxByteStream::new(Box::pin(
                        stream::iter(initial.map(Ok)).chain(tail),
                    )))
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
        let backend = InstaboxSandboxBackend::with_runtime_transport(
            config,
            Arc::new(control),
            Arc::new(Transport {
                mock,
                release: release_reply,
            }),
        );
        Self {
            backend,
            recorded,
            attachments,
            released,
            cleaned,
        }
    }

    pub(super) async fn stream(&self, idle: u64) -> ProcessEventStream {
        self.backend
            .stream_process(BackendStreamProcessRequest {
                sandbox_provider_ref: ProviderRef::new(ID),
                command: "/bin/true".to_owned(),
                args: Vec::new(),
                cwd: None,
                envs: BTreeMap::new(),
                stdout_limit: 128,
                stderr_limit: 128,
                deadline: Duration::from_secs(30),
                idle_timeout: Duration::from_secs(idle),
            })
            .await
            .unwrap()
    }

    pub(super) async fn opened(&mut self) -> Feed {
        self.attachments.recv().await.unwrap()
    }

    pub(super) fn frame(&self, kind: &str, fields: Value) -> Vec<u8> {
        self.recorded.lock().unwrap().frame(kind, fields)
    }

    pub(super) fn reconnect(&self) -> Vec<u8> {
        let state = self.recorded.lock().unwrap();
        let frame =
            json!({"version":1,"attempt":state.attempt,"kind":"reconnect","offset":state.offset});
        let exit = std::str::from_utf8(EXEC_OK).unwrap();
        format!(
            "event: stdout\ndata: {}\n\nevent: exit\ndata: {exit}\n\n",
            json!({"data":format!("{frame}\n")})
        )
        .into_bytes()
    }

    pub(super) fn actions(&self) -> Vec<String> {
        self.recorded.lock().unwrap().actions.clone()
    }
}

impl Recorded {
    fn frame(&mut self, kind: &str, fields: Value) -> Vec<u8> {
        let mut event = json!({"version":1,"attempt":self.attempt,"kind":kind});
        event
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let line = format!("{event}\n");
        let frame = json!({"version":1,"attempt":self.attempt,"kind":"data","offset":self.offset,"data":STANDARD.encode(&line)});
        self.offset += line.len() as u64;
        format!(
            "event: stdout\ndata: {}\n\n",
            json!({"data":format!("{frame}\n")})
        )
        .into_bytes()
    }
}
