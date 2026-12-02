//! Deterministic local control plane with scripted faults and request capture.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
};

use serde_json::{Value, json};
use tokio::task::{JoinHandle, JoinSet};

use super::{
    CREATED, INSTANCES, power, templates, tls,
    wire::{self, CapturedRequest, Reply},
};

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
    instances: BTreeMap<String, Value>,
    templates: BTreeMap<String, Value>,
    next_id: usize,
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
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl State {
    fn handle(&mut self, request: CapturedRequest) -> Reply {
        let reply = self
            .replies
            .pop_front()
            .unwrap_or_else(|| self.normal_reply(&request));
        self.requests.push(request);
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
            ("GET", _) => self.instances.get(id).map_or_else(
                || Reply::error(404, "not_found"),
                |row| Reply::json(200, row.clone()),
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
