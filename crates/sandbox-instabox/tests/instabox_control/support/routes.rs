//! Fake authentication, overrides, and machine and operation reads.

use super::{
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
        return state.overrides.remove(index).unwrap().reply;
    }
    let path = request.path.split('?').next().unwrap();
    if request.method == "GET" {
        if let Some(reference) = path.strip_prefix("/v1/machines/") {
            let machine = state.machines.get(reference).or_else(|| {
                state
                    .machines
                    .values()
                    .find(|row| row["name"].as_str() == Some(reference))
            });
            if let Some(machine) = machine {
                return Reply::json(200, machine.clone());
            }
        }
        if let Some(id) = path.strip_prefix("/v1/operations/")
            && let Some(operation) = state.operations.get(id)
        {
            return Reply::json(200, operation.clone());
        }
    }
    error(404, "not_found")
}
