//! Fake sleep and start routes and controlled polling waits.

use std::{
    collections::BTreeMap,
    future::pending,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use async_trait::async_trait;
use sandbox_agent37::Agent37Pacer;
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::wire::{CapturedRequest, Reply};

/// Answers instance power mutations and changes the instance read by GET.
pub(super) fn reply(
    instances: &mut BTreeMap<String, Value>,
    request: &CapturedRequest,
) -> Option<Reply> {
    let (id, action) = request
        .path
        .strip_prefix("/v1/instances/")?
        .split_once('/')?;
    let (target, sources): (_, &[_]) = match (request.method.as_str(), action) {
        ("POST", "sleep") => ("sleeping", &["running", "sleeping"]),
        ("POST", "start") => ("running", &["running", "stopped", "sleeping"]),
        _ => return None,
    };
    let Some(instance) = instances.get_mut(id) else {
        return Some(Reply::error(404, "not_found"));
    };
    if !instance["status"]
        .as_str()
        .is_some_and(|status| sources.contains(&status))
    {
        return Some(Reply::error(400, "invalid_request"));
    }
    instance["status"] = json!(target);
    Some(Reply::json(200, json!({"id": id, "status": target})))
}

/// Records each requested delay without advancing time.
#[derive(Default)]
pub(crate) struct RecordingPacer {
    waits: Mutex<Vec<Duration>>,
    held: OnceLock<Notify>,
}

impl RecordingPacer {
    /// Returns the durations in call order.
    pub(crate) fn waits(&self) -> Vec<Duration> {
        self.waits.lock().unwrap().clone()
    }

    /// Holds later waits and signals when one starts.
    pub(crate) fn hold_waits(&self) -> &Notify {
        self.held.get_or_init(Notify::new)
    }
}

#[async_trait]
impl Agent37Pacer for RecordingPacer {
    async fn wait(&self, duration: Duration) {
        self.waits.lock().unwrap().push(duration);
        if let Some(held) = self.held.get() {
            held.notify_one();
            pending::<()>().await;
        }
    }
}
