//! Fake authentication, overrides, and control route dispatch.

use serde_json::json;
use url::Url;

use super::{
    file_routes, machines, port_routes, resumable, runtime_routes, snapshots,
    state::{State, error},
    wire::{CapturedRequest, Reply},
};

pub(super) fn handle(state: &mut State, request: &CapturedRequest) -> Reply {
    if request.headers.get("x-api-key").map(String::as_str) != Some("fixture-key") {
        return error(401, "invalid_key");
    }
    if let Some(index) = state.overrides.iter().position(|entry| {
        entry.method == request.method
            && entry.path == request.path
            && entry.command_suffix.is_none_or(|suffix| {
                request.body["cmd"]
                    .as_str()
                    .is_some_and(|command| command.ends_with(suffix))
            })
    }) {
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
        ("GET", "/v1/snapshots") => snapshots::list(state),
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
            let target = &path["/v1/machines/".len()..];
            match target.split_once('/') {
                Some((id, "logs")) => runtime_routes::logs(state, id, &url),
                Some((id, "files/content")) => file_routes::download(state, request, id, &url),
                Some((id, "ports")) => port_routes::list(state, id),
                _ => machines::get(state, target),
            }
        }
        ("PUT", _) if path.starts_with("/v1/machines/") && path.ends_with("/files") => {
            let id = &path["/v1/machines/".len()..path.len() - "/files".len()];
            file_routes::upload(state, request, id, &url)
        }
        ("DELETE", _) if path.starts_with("/v1/machines/") => {
            machines::delete(state, request, &path["/v1/machines/".len()..])
        }
        ("POST", _) if path.starts_with("/v1/machines/") => {
            post_machine(state, request, &path["/v1/machines/".len()..])
        }
        ("GET", _) if path.starts_with("/v1/operations/") => {
            get_operation(state, &path["/v1/operations/".len()..])
        }
        ("GET", _) if path.starts_with("/v1/snapshots/") => {
            snapshots::get(state, &path["/v1/snapshots/".len()..])
        }
        ("DELETE", _) if path.starts_with("/v1/snapshots/") => {
            snapshots::delete(state, request, &path["/v1/snapshots/".len()..])
        }
        _ => error(404, "not_found"),
    }
}

fn post_machine(state: &mut State, request: &CapturedRequest, path: &str) -> Reply {
    match path.split_once('/') {
        Some((id, "suspend")) => resumable::suspend(state, request, id),
        Some((id, "resume")) => resumable::resume(state, request, id),
        Some((id, "snapshots")) => snapshots::create(state, request, id),
        Some((id, "exec")) => runtime_routes::exec(state, request, id),
        Some((id, "ports")) => port_routes::publish(state, request, id),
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
    if let Some(id) = operation["machineId"].as_str() {
        if operation["type"] == "delete" && operation["state"] == "succeeded" {
            state.machines.remove(id);
        } else {
            resumable::observe(state, id, &operation);
        }
    }
    Reply::json(200, operation)
}
