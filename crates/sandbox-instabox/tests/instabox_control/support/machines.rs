//! Fake machine lifecycle with scoped inventory and exact delete confirmation.

use std::collections::VecDeque;

use chrono::{DateTime, TimeDelta};
use serde_json::{Value, json};
use url::Url;

use super::{
    state::{State, error, machine, operation},
    wire::{CapturedRequest, Reply},
};

pub(super) fn create(state: &mut State, request: &CapturedRequest) -> Reply {
    let Some(name) = request.body["name"].as_str() else {
        return error(400, "bad_request");
    };
    let Some(operation_key) = request.body["metadata"]["sandbox.operation"].as_str() else {
        return error(400, "bad_request");
    };
    if request.headers.get("idempotency-key").map(String::as_str) != Some(operation_key) {
        return error(400, "bad_request");
    }
    if state.machines.values().any(|row| row["name"] == name) {
        return error(409, "operation_conflict");
    }
    let body = &request.body;
    let snapshot = body["snapshotId"].as_str();
    if let Some(snapshot_id) = snapshot {
        let Some(saved) = state.snapshots.iter().find(|row| row["id"] == snapshot_id) else {
            return error(404, "not_found");
        };
        if saved["status"] != "ready" {
            return error(409, "operation_conflict");
        }
    }
    let id = state.allocate_machine();
    let mut row = machine(&id, name, body["metadata"].clone());
    if let Some(source) = snapshot {
        row["snapshot"] = json!({"id": source});
    }
    if let Some(vcpus) = body["vcpus"].as_u64() {
        row["spec"]["vcpus"] = json!(vcpus);
        row["spec"]["memMiB"] = body["memMiB"].clone();
    }
    row["vault"] = body["vault"].clone();
    let idle = &body["autoSuspendAfterSeconds"];
    row["autoSuspendAfterSeconds"] = if idle == 0 { Value::Null } else { idle.clone() };
    row["maxRunMinutes"] = body["maxRunMinutes"].clone();
    if let Some(seconds) = body["deleteAfterSeconds"].as_i64() {
        let created_at = DateTime::parse_from_rfc3339(row["createdAt"].as_str().unwrap()).unwrap();
        row["deleteAt"] = json!(created_at + TimeDelta::seconds(seconds));
    }
    let operation_id = state.allocate_operation("create");
    let mut completed = operation(&operation_id, &id, "create", "succeeded");
    completed["machine"] = row.clone();
    state
        .operations
        .insert(operation_id.clone(), VecDeque::from([completed]));
    state.machines.insert(id.clone(), row);
    Reply::json(202, operation(&operation_id, &id, "create", "queued"))
}

pub(super) fn get(state: &State, url: &Url) -> Reply {
    let reference = &url.path()["/v1/machines/".len()..];
    if let Some(id) = reference.strip_suffix("/logs") {
        return logs(state, id);
    }
    let row = state.machines.get(reference).or_else(|| {
        state
            .machines
            .values()
            .find(|row| row["name"].as_str() == Some(reference))
    });
    row.map_or_else(
        || error(404, "not_found"),
        |row| Reply::json(200, row.clone()),
    )
}

fn logs(state: &State, id: &str) -> Reply {
    let Some(machine) = state.machines.get(id) else {
        return error(404, "not_found");
    };
    let operations = state
        .machine_operations
        .get(id)
        .map_or(&[][..], Vec::as_slice);
    Reply::json(
        200,
        json!({
            "machineId": id,
            "state": machine["state"],
            "console": "private fixture console output",
            "cursor": 30,
            "operations": operations,
        }),
    )
}

pub(super) fn list(state: &State, url: &Url) -> Reply {
    let filters = url
        .query_pairs()
        .filter_map(|(key, value)| {
            if key == "metadata" {
                let (key, value) = value.split_once(':')?;
                return Some((key.to_owned(), value.to_owned()));
            }
            None
        })
        .collect::<Vec<_>>();
    let rows = state
        .machines
        .values()
        .filter(|row| {
            filters
                .iter()
                .all(|(key, value)| row["metadata"][key].as_str() == Some(value))
        })
        .collect::<Vec<_>>();
    let cursor = url
        .query_pairs()
        .find(|(key, _)| key == "cursor")
        .map_or(0, |(_, value)| value.parse::<usize>().unwrap());
    let limit = url
        .query_pairs()
        .find(|(key, _)| key == "limit")
        .map_or(100, |(_, value)| value.parse::<usize>().unwrap());
    let page_size = state.page_size.map_or(limit, |size| size.min(limit));
    let start = cursor.min(rows.len());
    let end = (start + page_size).min(rows.len());
    let next = (end < rows.len()).then(|| end.to_string());
    Reply::json(
        200,
        json!({"machines": &rows[start..end], "nextCursor": next}),
    )
}

pub(super) fn delete(state: &mut State, request: &CapturedRequest, id: &str) -> Reply {
    if request.headers.get("x-confirm-delete").map(String::as_str) != Some(id) {
        return error(409, "delete_confirmation_required");
    }
    if !request.headers.contains_key("idempotency-key") {
        return error(400, "bad_request");
    }
    if !state.machines.contains_key(id) {
        return error(404, "not_found");
    }
    let operation_id = state.allocate_operation("delete");
    state.operations.insert(
        operation_id.clone(),
        VecDeque::from([operation(&operation_id, id, "delete", "succeeded")]),
    );
    Reply::json(202, operation(&operation_id, id, "delete", "running"))
}
