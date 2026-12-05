//! Production clients pointed at a local fake provider.

use std::sync::{Arc, Mutex};

use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
    control::client::ReqwestInstaboxControlApi,
    transport::{http::ReqwestInstaboxHttpTransport, settings::InstaboxHttpSettings},
};
use serde_json::Value;
use tokio::task::{JoinHandle, JoinSet};

use super::{
    routes, runtime_routes,
    runtime_state::RuntimeState,
    state::{Override, State},
    tls,
    wire::{self, CapturedRequest, Reply},
};

/// TLS server and isolated state for one test.
pub(crate) struct Fixture {
    pub(crate) origin: String,
    pub(crate) ca: Vec<u8>,
    state: Arc<Mutex<State>>,
    task: JoinHandle<()>,
}

impl Fixture {
    /// Starts a local listener that lives as long as the fixture.
    pub(crate) async fn start() -> Self {
        Self::listen(State::seeded()).await
    }

    /// Starts a local listener with no preexisting machines.
    pub(crate) async fn empty() -> Self {
        Self::listen(State::default()).await
    }

    async fn listen(state: State) -> Self {
        let (listener, acceptor, ca) = tls::listener().await;
        let origin = format!("https://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(state));
        let server_state = Arc::clone(&state);
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    connection = listener.accept() => {
                        let (socket, _) = connection.unwrap();
                        let acceptor = acceptor.clone();
                        let state = Arc::clone(&server_state);
                        connections.spawn(async move {
                            let Ok(mut stream) = acceptor.accept(socket).await else { return; };
                            let Ok(Some(request)) = wire::read(&mut stream).await else { return; };
                            let (reply, hold, delay) = {
                                let mut state = state.lock().unwrap();
                                let delay = runtime_routes::exec_reply_delay(&state.runtime, &request);
                                let reply = routes::handle(&mut state, &request);
                                state.requests.push(request);
                                state.runtime.handled.notify_one();
                                let hold = if matches!(&reply.body, wire::Body::Streaming { .. }) {
                                    state.runtime.stream_headers_hold.take()
                                } else {
                                    None
                                };
                                (reply, hold, delay)
                            };
                            if let Some(delay) = delay {
                                tokio::time::advance(delay).await;
                            }
                            if let Some(hold) = hold {
                                hold.received.notify_one();
                                hold.resume.notified().await;
                            }
                            let _ = wire::write(&mut stream, reply).await;
                        });
                    }
                    result = connections.join_next(), if !connections.is_empty() => {
                        result.unwrap().unwrap();
                    }
                }
            }
        });
        Self {
            origin,
            ca,
            state,
            task,
        }
    }

    /// Builds the production transport with the fixture TLS root.
    pub(crate) fn transport(&self, settings: InstaboxHttpSettings) -> ReqwestInstaboxHttpTransport {
        ReqwestInstaboxHttpTransport::with_settings(
            self.config("fixture-key"),
            settings,
            Some(&self.ca),
        )
        .unwrap()
    }

    /// Builds the typed control client over the production transport.
    pub(crate) fn control(&self, settings: InstaboxHttpSettings) -> ReqwestInstaboxControlApi {
        ReqwestInstaboxControlApi::with_transport(Arc::new(self.transport(settings)))
    }

    /// Builds the backend over the fixture's production HTTPS clients.
    pub(crate) fn backend(&self) -> InstaboxSandboxBackend {
        let transport = Arc::new(self.transport(Default::default()));
        InstaboxSandboxBackend::with_runtime_transport(
            self.config("fixture-key"),
            Arc::new(ReqwestInstaboxControlApi::with_transport(transport.clone())),
            transport,
        )
    }

    /// Inspects or updates one isolated runtime fixture.
    pub(crate) fn runtime<R>(&self, update: impl FnOnce(&mut RuntimeState) -> R) -> R {
        update(&mut self.state.lock().unwrap().runtime)
    }

    /// Overrides the next reply for an exact method and request target.
    pub(crate) fn reply_once(&self, method: &str, path: &str, reply: Reply) {
        self.state.lock().unwrap().overrides.push_back(Override {
            method: method.to_owned(),
            path: path.to_owned(),
            command_suffix: None,
            reply,
            dispatch: false,
        });
    }

    /// Dispatches the next create normally and replaces only its response.
    pub(crate) fn replace_create_reply(&self, reply: Reply) {
        self.replace_post_reply("/v1/machines", reply);
    }

    /// Replaces the response after the fake server handles the POST.
    pub(crate) fn replace_post_reply(&self, path: &str, reply: Reply) {
        self.state.lock().unwrap().overrides.push_back(Override {
            method: "POST".to_owned(),
            path: path.to_owned(),
            command_suffix: None,
            reply,
            dispatch: true,
        });
    }

    /// Overrides one exec action and optionally applies it before replacing its reply.
    pub(crate) fn reply_to_exec(
        &self,
        path: &str,
        command_suffix: &'static str,
        reply: Reply,
        dispatch: bool,
    ) {
        self.state.lock().unwrap().overrides.push_back(Override {
            method: "POST".to_owned(),
            path: path.to_owned(),
            command_suffix: Some(command_suffix),
            reply,
            dispatch,
        });
    }

    /// Installs or replaces one fake machine.
    pub(crate) fn put_machine(&self, row: Value) {
        let id = row["id"].as_str().unwrap().to_owned();
        self.state.lock().unwrap().machines.insert(id, row);
    }

    /// Reads a fake machine for providers' conflicting-reply cases.
    pub(crate) fn machine(&self, id: &str) -> Value {
        self.state.lock().unwrap().machines[id].clone()
    }

    /// Counts machines still in the fake account.
    pub(crate) fn machine_count(&self) -> usize {
        self.state.lock().unwrap().machines.len()
    }

    /// Finds the machine IDs recorded by successful creates from one snapshot.
    pub(crate) fn snapshot_restores(&self, snapshot: &str) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .operations
            .values()
            .filter_map(|states| states.back())
            .filter(|operation| {
                operation["type"] == "create"
                    && operation["state"] == "succeeded"
                    && operation["machine"]["snapshot"]["id"] == snapshot
            })
            .map(|operation| operation["machineId"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Limits the number of rows per inventory page for the test.
    pub(crate) fn set_page_size(&self, size: usize) {
        self.state.lock().unwrap().page_size = Some(size);
    }

    /// Selects whether the next successful resume reports preserved processes.
    pub(crate) fn set_resume_processes_preserved(&self, preserved: bool) {
        self.state.lock().unwrap().resume_processes_preserved = Some(preserved);
    }

    /// Sets the status visible after the next live snapshot's acknowledgment.
    pub(crate) fn set_snapshot_completion(&self, status: &'static str) {
        self.state.lock().unwrap().snapshot_completion = Some(status);
    }

    /// Inserts or replaces a saved snapshot.
    pub(crate) fn put_snapshot(&self, snapshot: Value) {
        let mut state = self.state.lock().unwrap();
        if let Some(row) = state
            .snapshots
            .iter_mut()
            .find(|row| row["id"] == snapshot["id"])
        {
            *row = snapshot;
        } else {
            state.snapshots.push(snapshot);
        }
    }

    /// Counts snapshots still in the fake account.
    pub(crate) fn snapshot_count(&self) -> usize {
        self.state.lock().unwrap().snapshots.len()
    }

    /// Supplies successive replies for one operation's progress.
    pub(crate) fn script_operation(&self, id: &str, states: impl IntoIterator<Item = Value>) {
        self.state
            .lock()
            .unwrap()
            .operations
            .insert(id.to_owned(), states.into_iter().collect());
    }

    /// Retrieves the requests received by this listener.
    pub(crate) fn captured(&self) -> Vec<CapturedRequest> {
        self.state.lock().unwrap().requests.clone()
    }

    /// Selects this listener as the API origin for the given key.
    pub(crate) fn config(&self, key: &str) -> InstaboxAdapterConfig {
        config(key).with_api_origin(&self.origin).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Configuration with one valid profile and an explicit fixture template.
pub(crate) fn config(key: &str) -> InstaboxAdapterConfig {
    InstaboxAdapterConfig::new(
        "fixture-backend",
        key,
        [("general".to_owned(), profile())].into(),
        InstaboxRuntimeConventions::new("fixture-template").unwrap(),
    )
    .unwrap()
}

/// A valid open fixture profile.
pub(crate) fn profile() -> InstaboxProfile {
    InstaboxProfile {
        size: InstaboxSize::new(4, 8192).unwrap(),
        allow_public_egress: true,
        denied_destinations: Vec::new(),
    }
}
