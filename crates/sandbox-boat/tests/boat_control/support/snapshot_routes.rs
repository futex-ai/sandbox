//! Fake Boat saved-snapshot endpoints with capture eligibility.

use serde_json::{Value, json};
use url::Url;

use super::{
    state::{State, error},
    wire::{CapturedRequest, Reply},
};

pub(super) fn save(state: &mut State, body: &Value) -> Reply {
    let source = body["sandboxId"].as_str().unwrap();
    let Some(row) = state.sandboxes.get(source) else {
        return error(404, "not_found");
    };
    if row["snapshots"] != true {
        return error(409, "snapshots_disabled");
    }
    let name = body["name"].as_str().unwrap();
    let snapshot = json!({"name":name,"status":state.snapshot_status,"sourceSandboxId":source,"createdAt":"2026-11-04T00:00:00Z"});
    state.snapshots.insert(name.to_owned(), snapshot.clone());
    state.save_reply.take().unwrap_or_else(|| {
        Reply::json(
            202,
            json!({"ok":true,"type":"snapshot.saved.saving","status":"saving","snapshot":snapshot}),
        )
    })
}

pub(super) fn list(state: &State, url: &Url) -> Reply {
    let Some((_, prefix)) = url.query_pairs().find(|(key, _)| key == "namePrefix") else {
        return error(400, "invalid_query");
    };
    let mut snapshots = state
        .snapshots
        .iter()
        .filter_map(|(name, row)| name.starts_with(prefix.as_ref()).then_some(row))
        .collect::<Vec<_>>();
    snapshots.sort_by(|left, right| right["createdAt"].as_str().cmp(&left["createdAt"].as_str()));
    Reply::json(
        200,
        json!({"ok":true,"type":"snapshot.saved.list","snapshots":snapshots}),
    )
}

pub(super) fn resource(state: &mut State, request: &CapturedRequest, name: &str) -> Reply {
    match request.method.as_str() {
        "GET" => state.snapshots.get(name).map_or_else(
            || error(404, "not_found"),
            |row| {
                Reply::json(
                    200,
                    json!({"ok":true,"type":"snapshot.saved.info","snapshot":row}),
                )
            },
        ),
        "DELETE" => {
            if state.snapshots.remove(name).is_none() {
                return error(404, "not_found");
            }
            Reply::json(
                200,
                json!({"ok":true,"type":"snapshot.saved.deleted","status":"deleted","name":name}),
            )
        }
        _ => error(400, "invalid_request"),
    }
}
