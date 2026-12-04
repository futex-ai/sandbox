//! Exec and operation log fixtures with exact command and bundle dispatch.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_runtime_assets::trusted_runtime::exit_codes;
use serde_json::{Value, json};
use url::Url;

use super::{
    file_actions, image_routes, port_tokens, runtime_frames,
    runtime_state::{Process, RuntimeState},
    state::{State, error, provider_error},
    terminal_routes,
    wire::{CapturedRequest, Reply},
};

const BOUNDARY_ENTRY: &str = " boundary_entry ";

pub(super) fn exec_reply_delay(
    state: &RuntimeState,
    request: &CapturedRequest,
) -> Option<Duration> {
    let delays = state.exec_reply_delays.as_ref()?;
    if request.method != "POST" || !request.path.ends_with("/exec") {
        return None;
    }
    let command = request.body["cmd"].as_str()?;
    Some(if command.contains(BOUNDARY_ENTRY) {
        delays.bootstrap
    } else {
        delays.other
    })
}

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
    if command.contains(" port_token_entry ") {
        return port_tokens::exec(
            &mut state.runtime.ports,
            request,
            id,
            machine["guestUser"].as_str().unwrap(),
            command,
        );
    }
    runtime(&mut state.runtime, request, id, command)
}

fn runtime(
    state: &mut RuntimeState,
    request: &CapturedRequest,
    machine: &str,
    command: &str,
) -> Reply {
    let words = command.split_whitespace().collect::<Vec<_>>();
    if command.contains(BOUNDARY_ENTRY) {
        let (bootstrap, _) = command
            .split_once(" controller-ancestor < /dev/null && ")
            .unwrap();
        let attempt = bootstrap
            .split_whitespace()
            .last()
            .unwrap()
            .trim_matches('\'');
        assert_eq!(attempt.len(), 32);
        assert!(
            state
                .attempts
                .insert(attempt.to_owned(), Process::default())
                .is_none()
        );
        if let Some(stdin) = request.body["stdin"].as_str() {
            assert!(command.contains(&format!("/{attempt}/bundle.json")));
            state.record_bundle(attempt, &STANDARD.decode(stdin).unwrap());
        }
        state.actions.push("bootstrap");
        return finished(state.boundary_exit);
    }
    let stream = request
        .headers
        .get("accept")
        .is_some_and(|value| value == "text/event-stream");
    if !stream && let Some(reply) = image_routes::handle(&mut state.image, machine, command) {
        return reply;
    }
    let [.., last] = words.as_slice() else {
        return error(400, "bad_request");
    };
    if !stream && let Some(reply) = terminal_routes::handle(state, request, machine, &words) {
        return reply;
    }
    if let Some((attempt, digest)) = loader_identity(&words)
        && state
            .attempts
            .get(attempt)
            .and_then(|process| process.digest.as_deref())
            != Some(digest)
    {
        state.actions.push("loader-refused");
        return if stream {
            runtime_frames::attach_exit(exit_codes::FAILED)
        } else {
            finished(exit_codes::FAILED)
        };
    }
    match words.as_slice() {
        [.., attempt, _, "supervise", "detached"] if !stream => {
            assert_eq!(state.attempts[*attempt].manifest["operation"], "process");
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
            state.actions.push("clean");
            if let Some(hold) = state.cleanup_hold.take() {
                return finished(0).held(Some(hold));
            }
            if let Some((status, code)) = state.files.cleanup_refusal {
                return provider_error(status, code, true, None, None);
            }
            state.attempts.remove(*attempt);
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

fn loader_identity<'a>(words: &[&'a str]) -> Option<(&'a str, &'a str)> {
    match words {
        [.., attempt, digest, "attach" | "supervise" | "assemble", _]
        | [
            ..,
            attempt,
            digest,
            "ack" | "assemble" | "clean" | "read" | "reconcile" | "reconcile-resolved" | "release"
            | "terminate" | "write",
        ] => Some((attempt, digest)),
        _ => None,
    }
}

pub(crate) fn exit(code: i32) -> Value {
    json!({"stdout": "", "stderr": "", "exitCode": code, "timedOut": false, "truncated": false})
}

pub(crate) fn finished(code: i32) -> Reply {
    Reply::json(200, exit(code))
}
