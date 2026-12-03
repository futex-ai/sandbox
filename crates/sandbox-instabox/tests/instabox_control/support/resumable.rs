//! Fake suspend and resume with transitions observed through operation polling.

use std::collections::VecDeque;

use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    one_shot::report_lifetime,
    state::{MACHINE_ID, State, error, machine, operation},
    wire::{CapturedRequest, Reply},
};

pub(crate) const MACHINE_PATH: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz";
pub(crate) const MACHINE_LOGS_PATH: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/logs?tail=1";
pub(crate) const SUSPEND_PATH: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/suspend";
pub(crate) const RESUME_PATH: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/resume";

/// Makes a machine observation for a given lifecycle state and lifetime label.
pub(crate) fn observation(state: &str, lifetime: &str) -> Value {
    let mut labels = json!({"sandbox.lifetime": lifetime});
    if lifetime == "one_shot" {
        labels["sandbox.ttl"] = json!("60");
    }
    let mut row = machine(MACHINE_ID, "transition-machine", labels);
    if lifetime == "one_shot" {
        report_lifetime(&mut row);
    }
    row["state"] = json!(state);
    row["runtime"]["ready"] = json!(state == "running");
    row
}

/// Builds a completed suspend recorded in machine history.
pub(crate) fn suspend_operation(trigger: Option<&str>) -> Value {
    let mut operation = json!({"type": "suspend", "state": "succeeded"});
    if let Some(trigger) = trigger {
        operation["trigger"] = json!(trigger);
    }
    operation
}

/// Returns the methods and paths received by the fake server.
pub(crate) fn call_targets(calls: &[CapturedRequest]) -> Vec<(&str, &str)> {
    calls
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect()
}

/// Gives the GET targets for a machine observation.
pub(crate) fn machine_reads(include_history: bool) -> &'static [(&'static str, &'static str)] {
    if include_history {
        &[("GET", MACHINE_PATH), ("GET", MACHINE_LOGS_PATH)]
    } else {
        &[("GET", MACHINE_PATH)]
    }
}

pub(super) fn suspend(state: &mut State, request: &CapturedRequest, id: &str) -> Reply {
    if request.body != json!({}) {
        return error(400, "bad_request");
    }
    transition(state, request, id, "suspend", "running", "suspending")
}

pub(super) fn resume(state: &mut State, request: &CapturedRequest, id: &str) -> Reply {
    if request.body != json!({"vault": false}) {
        return error(400, "bad_request");
    }
    transition(state, request, id, "resume", "suspended", "resuming")
}

fn transition(
    state: &mut State,
    request: &CapturedRequest,
    id: &str,
    kind: &str,
    from: &str,
    pending: &str,
) -> Reply {
    if !matches!(
        request.headers.get("idempotency-key").and_then(|key| key.parse::<Uuid>().ok()),
        Some(key) if key.get_version_num() == 4
    ) {
        return error(400, "bad_request");
    }
    let Some(machine) = state.machines.get_mut(id) else {
        return error(404, "not_found");
    };
    if machine["state"] != from {
        return error(409, "operation_conflict");
    }
    machine["state"] = json!(pending);
    machine["runtime"]["ready"] = json!(false);
    let operation_id = state.allocate_operation(kind);
    state.operations.insert(
        operation_id.clone(),
        VecDeque::from([operation(&operation_id, id, kind, "succeeded")]),
    );
    Reply::json(202, operation(&operation_id, id, kind, "running"))
}

pub(super) fn observe(state: &mut State, id: &str, operation: &Value) {
    let Some(machine) = state.machines.get_mut(id) else {
        return;
    };
    match (operation["type"].as_str(), operation["state"].as_str()) {
        (Some("suspend"), Some("succeeded")) => {
            machine["state"] = json!("suspended");
            machine["runtime"]["ready"] = json!(false);
        }
        (Some("resume"), Some("succeeded")) => {
            machine["state"] = json!("running");
            machine["vault"] = json!(false);
            machine["runtime"]["ready"] = json!(true);
            machine["runtime"]["processesPreserved"] =
                json!(state.resume_processes_preserved.unwrap_or(true));
        }
        (Some("resume"), Some("failed")) if operation["error"]["code"] == "restore_failed" => {
            machine["state"] = json!("stopped");
            machine["runtime"]["ready"] = json!(false);
        }
        _ => (),
    }
}
