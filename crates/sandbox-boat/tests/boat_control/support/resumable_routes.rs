//! Scripted stop and resume progress for the local Boat API.

use serde_json::{Value, json};

use super::{
    state::State,
    wire::{CapturedRequest, Reply},
};

#[derive(Default)]
pub struct Progress {
    pub stop_pending_reads: Option<usize>,
    pub archive_pending_reads: usize,
    pub deadline_archive_pending_reads: Option<usize>,
    pub delete_sandbox_on_stop_read: bool,
    pub resume: Option<Resume>,
}

pub enum Resume {
    PendingReads(usize),
    Stalled,
}

pub(super) fn handle(state: &mut State, request: &CapturedRequest, path: &str) -> Option<Reply> {
    let resource = path.strip_prefix("/api/v1/sandboxes/")?;
    let (id, action) = resource.split_once('/').unwrap_or((resource, ""));
    let progress = &mut state.resumable;
    if progress.delete_sandbox_on_stop_read
        && request.method == "GET"
        && action.starts_with("stops/")
    {
        state.sandboxes.remove(id);
        return None;
    }
    let sandbox = state.sandboxes.get_mut(id)?;
    match (request.method.as_str(), action) {
        ("GET", "") => read_sandbox(sandbox, progress),
        ("GET", stop_path) => {
            if let Some(stop_id) = stop_path.strip_prefix("stops/")
                && sandbox["stop"]["id"] == stop_id
                && sandbox["stop"]["status"] == "pending"
                && let Some(pending) = &mut progress.stop_pending_reads
                && complete(pending)
            {
                sandbox["stop"]["status"] = json!("completed");
            }
        }
        ("POST", "resume") if progress.resume.is_some() => {
            sandbox["state"] = json!("provisioning");
            sandbox["ttlSeconds"] = request.body["ttlSeconds"].clone();
            sandbox["stop"] = Value::Null;
            return Some(Reply::json(
                202,
                json!({"ok":true,"type":"sandbox.resuming",
                "id":id,"status":"resuming","sandbox":{"id":id,"state":"provisioning"}}),
            ));
        }
        _ => {}
    }
    None
}

fn read_sandbox(sandbox: &mut Value, progress: &mut Progress) {
    if progress.stop_pending_reads.is_some()
        && sandbox["state"] == "archiving"
        && sandbox["stop"]["status"] == "completed"
        && complete(&mut progress.archive_pending_reads)
    {
        sandbox["state"] = json!("archived");
    }
    if sandbox["state"] == "archiving"
        && sandbox["stop"].is_null()
        && progress
            .deadline_archive_pending_reads
            .as_mut()
            .is_some_and(complete)
    {
        sandbox["state"] = json!("archived");
    }
    if sandbox["state"] == "provisioning"
        && let Some(Resume::PendingReads(pending)) = &mut progress.resume
        && complete(pending)
    {
        sandbox["state"] = json!("ready");
    }
}

fn complete(pending: &mut usize) -> bool {
    if *pending == 0 {
        return true;
    }
    *pending -= 1;
    false
}
