//! Local control and exec planes with scripted faults and request capture.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
};

use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};
use tokio::task::{JoinHandle, JoinSet};

use super::{
    CREATED, INSTANCES, ingress_routes, power,
    runtime_frames::PollStep,
    runtime_routes::{self, Action},
    runtime_state::{Fault, RuntimeState},
    templates, tls,
    wire::{self, CapturedRequest, Reply},
};

mod terminal_access;

pub(crate) struct FakeServer {
    pub(crate) origin: String,
    pub(crate) root_pem: Vec<u8>,
    state: Arc<Mutex<State>>,
    task: JoinHandle<()>,
}

#[derive(Default)]
struct State {
    requests: Vec<CapturedRequest>,
    replies: VecDeque<Reply>,
    signed_url_replies: VecDeque<Reply>,
    instances: BTreeMap<String, Value>,
    templates: BTreeMap<String, Value>,
    next_id: usize,
    runtime: RuntimeState,
    change: Arc<Notify>,
    exec_gates: Option<mpsc::UnboundedSender<Arc<Notify>>>,
}

impl FakeServer {
    pub(crate) async fn start() -> Self {
        let (listener, acceptor, root_pem) = tls::listener().await;
        let origin = format!("https://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let task = {
            let state = state.clone();
            tokio::spawn(async move {
                let mut connections = JoinSet::new();
                loop {
                    tokio::select! {
                        accepted = listener.accept() => {
                            let (stream, _) = accepted.unwrap();
                            let acceptor = acceptor.clone();
                            let state = state.clone();
                            connections.spawn(async move {
                                let Ok(mut stream) = acceptor.accept(stream).await else { return };
                                let request = wire::read(&mut stream).await;
                                let reply = state.lock().unwrap().handle(request);
                                wire::write(&mut stream, reply).await;
                            });
                        }
                        finished = connections.join_next(), if !connections.is_empty() => {
                            finished.unwrap().unwrap();
                        }
                    }
                }
            })
        };
        Self {
            origin,
            root_pem,
            state,
            task,
        }
    }

    pub(crate) fn reply(&self, reply: Reply) {
        self.state.lock().unwrap().replies.push_back(reply);
    }

    /// Replaces the next signed URL reply.
    pub(crate) fn signed_url_reply(&self, reply: Reply) {
        self.state
            .lock()
            .unwrap()
            .signed_url_replies
            .push_back(reply);
    }

    pub(crate) fn requests(&self) -> Vec<CapturedRequest> {
        self.state.lock().unwrap().requests.clone()
    }

    pub(crate) fn remaining_instances(&self) -> usize {
        self.state.lock().unwrap().instances.len()
    }

    /// Counts templates still present after snapshot cleanup.
    pub(crate) fn remaining_templates(&self) -> usize {
        self.state.lock().unwrap().templates.len()
    }

    /// Scripts a fault for the next matching runtime action.
    pub(crate) fn runtime_fault(&self, action: Action, fault: Fault) {
        self.state
            .lock()
            .unwrap()
            .runtime
            .faults
            .push_back((action, fault));
    }

    /// Lets a test release each exec response after advancing its clock.
    pub(crate) fn gate_exec_replies(&self) -> mpsc::UnboundedReceiver<Arc<Notify>> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.state.lock().unwrap().exec_gates = Some(sender);
        receiver
    }

    /// Provides the poll replies for a launched process.
    pub(crate) fn fixed_polls(&self, polls: Vec<PollStep>) {
        self.state.lock().unwrap().runtime.polls = Some(polls);
    }

    /// Replaces polls for the screen capability command.
    pub(crate) fn capability_polls(&self, polls: Vec<PollStep>) {
        self.state.lock().unwrap().runtime.capability_polls = Some(polls);
    }

    /// Sets the provider status for an existing instance.
    pub(crate) fn status(&self, id: &str, status: &str) {
        self.state.lock().unwrap().instances.get_mut(id).unwrap()["status"] = json!(status);
    }

    /// Returns captured runtime calls, including retries.
    pub(crate) fn runtime_calls(&self) -> Vec<Action> {
        self.state.lock().unwrap().runtime.calls.clone()
    }

    /// Returns runtime actions that the fake provider applied.
    pub(crate) fn runtime_actions(&self) -> Vec<Action> {
        self.state.lock().unwrap().runtime.actions.clone()
    }

    /// Returns the decoded arguments of each port guard call.
    pub(crate) fn port_guard_arguments(&self) -> Vec<Vec<String>> {
        self.state
            .lock()
            .unwrap()
            .runtime
            .port_guard_arguments
            .clone()
    }

    /// Returns the manifests from completed uploads.
    pub(crate) fn manifests(&self) -> Vec<Value> {
        self.state.lock().unwrap().runtime.manifests.clone()
    }

    pub(crate) fn file_state(&self) -> (usize, usize) {
        let state = self.state.lock().unwrap();
        (
            state.runtime.attempts.len(),
            state.runtime.files.fences.len(),
        )
    }

    pub(crate) fn file_download_sizes(&self) -> Vec<usize> {
        self.state
            .lock()
            .unwrap()
            .runtime
            .files
            .download_sizes
            .clone()
    }

    /// Waits for at least this many calls for the given runtime action.
    pub(crate) async fn wait_action(&self, action: Action, count: usize) {
        self.wait_for(|state| {
            state
                .runtime
                .calls
                .iter()
                .filter(|&&value| value == action)
                .count()
                >= count
        })
        .await;
    }

    /// Waits for at least this many captured requests.
    pub(crate) async fn wait_requests(&self, count: usize) {
        self.wait_for(|state| state.requests.len() >= count).await;
    }

    async fn wait_for(&self, ready: impl Fn(&State) -> bool) {
        loop {
            let notify = {
                let state = self.state.lock().unwrap();
                if ready(&state) {
                    return;
                }
                state.change.clone()
            };
            notify.notified().await;
        }
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl State {
    fn handle(&mut self, request: CapturedRequest) -> Reply {
        let mut reply = self
            .replies
            .pop_front()
            .unwrap_or_else(|| self.normal_reply(&request));
        if let Some(gates) = self.exec_gates.as_ref()
            && request.method == "POST"
            && request.path.ends_with("/exec")
        {
            let gate = Arc::new(Notify::new());
            gates.send(gate.clone()).unwrap();
            reply = reply.after(Some(gate));
        }
        self.requests.push(request);
        self.change.notify_one();
        reply
    }

    fn normal_reply(&mut self, request: &CapturedRequest) -> Reply {
        if let Some(reply) = power::reply(&mut self.instances, request)
            .or_else(|| templates::reply(&mut self.templates, &self.instances, request))
        {
            return reply;
        }
        let id = request.path.strip_prefix("/v1/instances/").unwrap_or("");
        match (request.method.as_str(), request.path.as_str()) {
            ("POST", INSTANCES) => {
                self.next_id += 1;
                let id = format!("box{:07}", self.next_id);
                let row = instance_for(&id, &request.body);
                self.instances.insert(id, row.clone());
                Reply::json(201, row)
            }
            ("GET", INSTANCES) => Reply::json(
                200,
                json!({"data": self.instances.values().rev().collect::<Vec<_>>()}),
            ),
            ("POST", _) if id.ends_with("/signed-url") => {
                ingress_routes::handle(&self.instances, id, request, &mut self.signed_url_replies)
            }
            ("POST", _) if id.ends_with("/exec") => {
                let id = id.strip_suffix("/exec").unwrap();
                match self.instances.get_mut(id) {
                    Some(row) => runtime_routes::handle(&mut self.runtime, id, row, request),
                    None => Reply::error(404, "not_found"),
                }
            }
            ("GET", _) => self.instances.get_mut(id).map_or_else(
                || Reply::error(404, "not_found"),
                |row| {
                    let response = row.clone();
                    if self.runtime.waking.remove(id) {
                        row["status"] = json!("running");
                    }
                    Reply::json(200, response)
                },
            ),
            ("DELETE", _) => match self.instances.remove(id) {
                Some(_) => Reply::json(200, json!({"id": id, "deleted": true})),
                None => Reply::error(404, "not_found"),
            },
            _ => Reply::error(404, "not_found"),
        }
    }
}

pub(crate) fn instance_for(id: &str, create: &Value) -> Value {
    let mut row = create.clone();
    row.as_object_mut().unwrap().remove("env");
    row["id"] = json!(id);
    row["status"] = json!("running");
    row["network"] = json!("allow-all");
    row["public_ports"] = json!([]);
    row["created"] = json!(CREATED);
    row["past_due"] = json!(false);
    row["status_reason"] = Value::Null;
    row
}
