//! Fake sleep and start routes and instant polling waits.

use std::{collections::BTreeMap, sync::Mutex, time::Duration};

use async_trait::async_trait;
use sandbox_agent37::Agent37Pacer;
use serde_json::{Value, json};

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
pub(crate) struct RecordingPacer(Mutex<Vec<Duration>>);

impl RecordingPacer {
    /// Returns the durations in call order.
    pub(crate) fn waits(&self) -> Vec<Duration> {
        self.0.lock().unwrap().clone()
    }
}

#[async_trait]
impl Agent37Pacer for RecordingPacer {
    async fn wait(&self, duration: Duration) {
        self.0.lock().unwrap().push(duration);
    }
}
