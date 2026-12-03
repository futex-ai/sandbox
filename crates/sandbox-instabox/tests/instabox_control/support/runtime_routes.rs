//! Exec and operation log fixtures with exact command and bundle dispatch.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use url::Url;

use super::{
    file_actions, runtime_frames,
    runtime_state::{Process, RuntimeState},
    state::{State, error},
    wire::{CapturedRequest, Reply},
};

pub(super) fn logs(state: &State, id: &str, url: &Url) -> Reply {
    if !state.machines.contains_key(id) || url.query() != Some("tail=1") {
        return error(404, "not_found");
    }
    let body = state
        .runtime
        .logs
        .get(id)
        .cloned()
        .unwrap_or_else(|| json!({"machineId": id, "operations": [], "console": ""}));
    Reply::json(200, body)
}

pub(super) fn exec(state: &mut State, request: &CapturedRequest, id: &str) -> Reply {
    let Some(machine) = state.machines.get_mut(id) else {
        return error(404, "not_found");
    };
    if machine["state"] == "suspended" {
        let latest = state
            .runtime
            .logs
            .get(id)
            .and_then(|log| log["operations"].as_array())
            .and_then(|operations| operations.last());
        if !latest.is_some_and(|operation| {
            operation["type"] == "suspend"
                && operation["state"] == "succeeded"
                && matches!(
                    operation["trigger"].as_str(),
                    Some("idle" | "memory_pressure")
                )
        }) {
            return error(409, "machine_not_running");
        }
        machine["state"] = json!("running");
        machine["runtime"]["ready"] = json!(true);
    }
    assert!(matches!(
        request.body["timeoutSeconds"].as_u64(),
        Some(1..=600)
    ));
    assert_eq!(request.body["noHistory"], true);
    let Some(command) = request.body["cmd"].as_str() else {
        return error(400, "bad_request");
    };
    runtime(&mut state.runtime, request, id, command)
}

fn runtime(
    state: &mut RuntimeState,
    request: &CapturedRequest,
    machine: &str,
    command: &str,
) -> Reply {
    let words = command.split_whitespace().collect::<Vec<_>>();
    if command.contains(" boundary_entry ") {
        let stdin = request.body["stdin"].as_str().unwrap();
        let decoded = STANDARD.decode(stdin).unwrap();
        let bundle: Value = serde_json::from_slice(&decoded).unwrap();
        let attempt = bundle["attempt"].as_str().unwrap();
        assert!(command.contains(&format!("/{attempt}/bundle.json")));
        let manifest = bundle["manifest"].clone();
        state.manifests.push(manifest.clone());
        state.attempts.insert(
            attempt.to_owned(),
            Process {
                manifest,
                ..Default::default()
            },
        );
        state.actions.push("bootstrap");
        return finished(state.boundary_exit);
    }
    let stream = request
        .headers
        .get("accept")
        .is_some_and(|value| value == "text/event-stream");
    let [.., last] = words.as_slice() else {
        return error(400, "bad_request");
    };
    match words.as_slice() {
        [.., attempt, _, "supervise", "detached"] if !stream => {
            assert!(state.attempts.contains_key(*attempt));
            state.actions.push("supervise");
        }
        [.., attempt, _, "attach", argument] if stream => {
            state.actions.push("attach");
            let (offset, window) = argument.trim_matches('\'').split_once(':').unwrap();
            let offset = offset.parse().unwrap();
            assert!(matches!(window.parse::<u64>(), Ok(1..=540000)));
            state.offsets.push(offset);
            return runtime_frames::attach(state, attempt, offset);
        }
        [.., attempt, _, "release"] if !stream => {
            state.actions.push("release");
            state.attempts[*attempt].released.notify_one();
            state.released.notify_one();
        }
        [.., attempt, _, "ack"] if !stream => {
            state.actions.push("ack");
            state.attempts[*attempt].ack.notify_one();
        }
        [.., _, _, "terminate"] if !stream => {
            state.actions.push("terminate");
            state.terminated.notify_one();
        }
        [.., attempt, _, "clean"] if !stream => {
            state.attempts.remove(*attempt);
            state.actions.push("clean");
            state.cleaned.notify_one();
        }
        _ if !stream && last.len() == 32 && last.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
            state.attempts.remove(*last);
            state.actions.push("abandon");
            state.cleaned.notify_one();
        }
        _ if !stream => {
            return file_actions::handle(state, request, machine, &words)
                .unwrap_or_else(|| error(400, "bad_request"));
        }
        _ => return error(400, "bad_request"),
    }
    finished(0)
}

pub(super) fn exit(code: i32) -> Value {
    json!({"stdout": "", "stderr": "", "exitCode": code, "timedOut": false, "truncated": false})
}

pub(super) fn finished(code: i32) -> Reply {
    Reply::json(200, exit(code))
}
