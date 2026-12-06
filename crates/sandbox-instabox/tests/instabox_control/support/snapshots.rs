//! Fake snapshot capture, inventory, inspection, and confirmed removal.

use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    state::{State, error},
    wire::{Body, CapturedRequest, Reply},
};

pub(crate) const SNAPSHOT_CREATE_PATH: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/snapshots";
pub(crate) const SNAPSHOT_LIST_PATH: &str = "/v1/snapshots";
pub(crate) const SNAPSHOT_PATH: &str = "/v1/snapshots/sn_abcdefghijklmnopqrstuvwxyz";
pub(crate) const CAPTURED_SNAPSHOT_ID: &str = "sn_aaaaaaaaaaaaaaaaaaaaaaaaab";
pub(crate) const SNAPSHOT_OPERATION_MARKER: &str =
    "sandbox-operation:019b0000-0000-7000-8000-000000000007";
pub(crate) const OTHER_SNAPSHOT_OPERATION_MARKER: &str =
    "sandbox-operation:019b0000-0000-7000-8000-000000000008";
pub(crate) const INVALID_SNAPSHOT_OPERATION_MARKER: &str = "sandbox-operation:not-an-operation-id";

/// Makes a snapshot with the provider's required wire fields.
pub(crate) fn snapshot(id: &str, name: &str, source: &str, status: &str) -> Value {
    json!({
        "id": id,
        "name": name,
        "sourceMachineId": source,
        "status": status,
        "orgId": "fixture-org",
        "sourceSnapshotSeq": 0,
        "template": {"id": "fixture-template", "version": "v1", "digest": "sha256:fixture"},
        "rootSizeBytes": 1073741824,
        "createdAt": "2026-12-01T12:00:01Z",
    })
}

/// Makes a snapshot with the description supplied at capture, if any.
pub(crate) fn snapshot_with_description(
    id: &str,
    name: &str,
    source: &str,
    status: &str,
    description: Option<&str>,
) -> Value {
    let mut row = snapshot(id, name, source, status);
    if let Some(description) = description {
        row["description"] = json!(description);
    }
    row
}

pub(super) fn create(state: &mut State, request: &CapturedRequest, source: &str) -> Reply {
    let Some(machine) = state.machines.get(source) else {
        return error(404, "not_found");
    };
    let Some(name) = request.body["name"].as_str() else {
        return error(400, "bad_request");
    };
    let description = request.body["description"].as_str();
    let mut expected_body = json!({"name": name});
    if let Some(description) = description {
        expected_body["description"] = json!(description);
    }
    if request.body != expected_body
        || request
            .headers
            .get("idempotency-key")
            .is_none_or(|key| key.parse::<Uuid>().is_err())
    {
        return error(400, "bad_request");
    }
    if state.snapshots.iter().any(|row| row["name"] == name) {
        return error(409, "operation_conflict");
    }
    let (status, initial) = match machine["state"].as_str() {
        Some("running") => (202, "pending"),
        Some("stopped") => (201, "ready"),
        _ => return error(409, "machine_not_running"),
    };
    let id = state.allocate_snapshot();
    let reply = snapshot_with_description(&id, name, source, initial, description);
    let mut saved = reply.clone();
    let completion = if initial == "pending" {
        state.snapshot_completion.take().unwrap_or("ready")
    } else {
        "ready"
    };
    saved["status"] = json!(completion);
    if completion == "failed" {
        saved["error"] = json!("fixture snapshot capture failed");
    }
    state.snapshots.push(saved);
    Reply::json(status, reply)
}

pub(super) fn list(state: &State) -> Reply {
    Reply::json(200, json!({"snapshots": state.snapshots}))
}

pub(super) fn get(state: &State, id: &str) -> Reply {
    state
        .snapshots
        .iter()
        .find(|row| row["id"] == id)
        .map_or_else(
            || error(404, "not_found"),
            |snapshot| Reply::json(200, snapshot.clone()),
        )
}

pub(super) fn delete(state: &mut State, request: &CapturedRequest, id: &str) -> Reply {
    if request.headers.get("x-confirm-delete").map(String::as_str) != Some(id) {
        return error(409, "delete_confirmation_required");
    }
    if !matches!(
        request.headers.get("idempotency-key").and_then(|key| key.parse::<Uuid>().ok()),
        Some(key) if key.get_version_num() == 4
    ) {
        return error(400, "bad_request");
    }
    let Some(index) = state.snapshots.iter().position(|row| row["id"] == id) else {
        return error(404, "not_found");
    };
    state.snapshots.remove(index);
    Reply {
        status: 204,
        headers: Vec::new(),
        body: Body::Fixed(Vec::new()),
    }
}
