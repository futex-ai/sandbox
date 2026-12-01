//! Fake Boat host, stop, resume, timeout, and network endpoints.

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

use super::{
    state::{STOP_ID, State, error},
    wire::{CapturedRequest, Reply},
};

pub(super) fn handle(state: &mut State, request: &CapturedRequest, path: &str) -> Option<Reply> {
    let mut segments = path.strip_prefix("/api/v1/sandboxes/")?.split('/');
    let id = segments.next()?;
    let operation = segments.next();
    let operation_id = segments.next();
    if segments.next().is_some() {
        return None;
    }
    let method = request.method.as_str();
    let row = state.sandboxes.get_mut(id);
    Some(match (method, operation, operation_id) {
        ("POST", Some("host"), None) => host(row, &request.body),
        ("POST", Some("stop"), None) => stop(id, row),
        ("GET", Some("stops"), Some(stop_id)) => get_stop(id, stop_id, row),
        ("POST", Some("resume"), None) => {
            set_timeout(id, row, &request.body, true, (state.deadline_clock)())
        }
        ("PATCH", None, None) => {
            set_timeout(id, row, &request.body, false, (state.deadline_clock)())
        }
        ("GET", Some("network"), None) => network(id, row),
        _ => return None,
    })
}

fn host(row: Option<&mut Value>, request: &Value) -> Reply {
    let Some(row) = row else {
        return error(404, "not_found");
    };
    let port = request["port"].as_u64().unwrap();
    let label = row["subdomain"].as_str().unwrap_or("box-node-fixture");
    Reply::json(
        200,
        json!({
            "ok":true, "type":"port.hosted", "success":true, "port":port,
            "url":format!("https://{label}-{port}.on.boat.dev?_token=fixture-port-token"),
            "isProtected":true, "access":"private", "localhost":request["localhost"]
        }),
    )
}

fn stop(id: &str, row: Option<&mut Value>) -> Reply {
    let Some(row) = row else {
        return error(404, "not_found");
    };
    let archived = row["state"] == "archived";
    let (http_status, status) = if archived {
        (200, "archived")
    } else {
        row["state"] = json!("archiving");
        if row["stop"].is_null() {
            row["stop"] = json!({"id":STOP_ID,"status":"pending","forced":false});
        }
        (202, "archiving")
    };
    Reply::json(
        http_status,
        json!({
            "ok":true, "type":"sandbox.stopping", "id":id, "status":status,
            "sandbox":row, "forced":false, "operation":row["stop"],
            "statusUrl":format!("/api/v1/sandboxes/{id}/stops/{STOP_ID}")
        }),
    )
}

fn get_stop(id: &str, stop_id: &str, row: Option<&mut Value>) -> Reply {
    let Some(row) = row else {
        return error(404, "not_found");
    };
    if row["stop"]["id"].as_str() != Some(stop_id) {
        return error(404, "not_found");
    }
    Reply::json(
        200,
        json!({"ok":true,"type":"stop.status","id":id,"stop":row["stop"]}),
    )
}

fn set_timeout(
    id: &str,
    row: Option<&mut Value>,
    request: &Value,
    resume: bool,
    now: DateTime<Utc>,
) -> Reply {
    let Some(row) = row else {
        return error(404, "not_found");
    };
    row["ttlSeconds"] = request["ttlSeconds"].clone();
    let deadline = now + TimeDelta::seconds(request["ttlSeconds"].as_i64().unwrap());
    row["archiveAfter"] = json!(deadline);
    if resume {
        row["state"] = json!("ready");
        return Reply::json(
            200,
            json!({"ok":true,"type":"sandbox.resuming","id":id,"status":"running","sandbox":row}),
        );
    }
    Reply::json(
        200,
        json!({"ok":true,"type":"sandbox.updated","sandbox":row}),
    )
}

fn network(id: &str, row: Option<&mut Value>) -> Reply {
    let Some(row) = row else {
        return error(404, "not_found");
    };
    let policy = row.get("network").cloned().unwrap_or_else(|| {
        json!({
            "mode":"open", "allow":[], "inbound":"open", "status":"none",
            "source":"default", "apiBound":false, "updatedAt":null
        })
    });
    Reply::json(
        200,
        json!({
            "ok":true,"type":"network.info","network":policy,
            "sandbox":{"id":id,"state":row["state"]}
        }),
    )
}
