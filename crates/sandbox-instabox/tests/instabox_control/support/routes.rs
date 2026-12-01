//! Fake authentication, overrides, and control route dispatch.

use serde_json::json;
use url::Url;

use super::{
    machines,
    state::{State, error},
    wire::{CapturedRequest, Reply},
};

pub(super) fn handle(state: &mut State, request: &CapturedRequest) -> Reply {
    if request.headers.get("x-api-key").map(String::as_str) != Some("fixture-key") {
        return error(401, "invalid_key");
    }
    if let Some(index) = state
        .overrides
        .iter()
        .position(|entry| entry.method == request.method && entry.path == request.path)
    {
        let override_reply = state.overrides.remove(index).unwrap();
        if override_reply.dispatch {
            dispatch(state, request);
        }
        return override_reply.reply;
    }
    dispatch(state, request)
}

fn dispatch(state: &mut State, request: &CapturedRequest) -> Reply {
    let url = Url::parse(&format!("https://fixture{}", request.path)).unwrap();
    let path = url.path();
    match (request.method.as_str(), path) {
        ("GET", "/v1/machines") => machines::list(state, &url),
        ("POST", "/v1/machines") => machines::create(state, request),
        ("GET", "/v1/me") => Reply::json(
            200,
            json!({
                "userId": 1,
                "login": "fixture-user",
                "allowedSpecs": [
                    {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
                    {"vcpus": 2, "memMiB": 4096, "persistentDiskGiB": 20},
                    {"vcpus": 8, "memMiB": 16384, "persistentDiskGiB": 20},
                ],
            }),
        ),
        ("GET", _) if path.starts_with("/v1/machines/") => {
            machines::get(state, &path["/v1/machines/".len()..])
        }
        ("DELETE", _) if path.starts_with("/v1/machines/") => {
            machines::delete(state, request, &path["/v1/machines/".len()..])
        }
        ("GET", _) if path.starts_with("/v1/operations/") => {
            get_operation(state, &path["/v1/operations/".len()..])
        }
        _ => error(404, "not_found"),
    }
}

fn get_operation(state: &mut State, id: &str) -> Reply {
    let Some(script) = state.operations.get_mut(id) else {
        return error(404, "not_found");
    };
    let operation = if script.len() > 1 {
        script.pop_front()
    } else {
        script.front().cloned()
    };
    let Some(operation) = operation else {
        return error(404, "not_found");
    };
    if operation["type"] == "delete"
        && operation["state"] == "succeeded"
        && let Some(id) = operation["machineId"].as_str()
    {
        state.machines.remove(id);
    }
    Reply::json(200, operation)
}
