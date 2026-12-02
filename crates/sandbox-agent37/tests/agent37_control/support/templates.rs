//! Fake snapshot capture, template reads, and template deletion.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    CREATED,
    wire::{CapturedRequest, Reply},
};

/// Handles the snapshot and template routes used by the control-plane tests.
pub(super) fn reply(
    templates: &mut BTreeMap<String, Value>,
    instances: &BTreeMap<String, Value>,
    request: &CapturedRequest,
) -> Option<Reply> {
    if let Some(name) = request.path.strip_prefix("/v1/templates/") {
        return Some(match request.method.as_str() {
            "GET" => match templates.get_mut(name) {
                Some(template) => {
                    template["status"] = json!("ready");
                    Reply::json(200, template.clone())
                }
                None => Reply::error(404, "not_found"),
            },
            "DELETE" if templates.remove(name).is_some() => {
                Reply::json(200, json!({"name": name, "deleted": true}))
            }
            _ => Reply::error(404, "not_found"),
        });
    }
    let id = request
        .path
        .strip_prefix("/v1/instances/")?
        .strip_suffix("/snapshot")?;
    if request.method != "POST" {
        return None;
    }
    let Some(source) = instances.get(id) else {
        return Some(Reply::error(404, "not_found"));
    };
    if !matches!(
        source["status"].as_str(),
        Some("running" | "stopped" | "sleeping")
    ) {
        return Some(Reply::error(400, "invalid_request"));
    }
    let name = request.body["name"].as_str().unwrap();
    let template = json!({
        "name": name,
        "scope": "workspace",
        "description": request.body["description"],
        "status": "saving",
        "revision": 1,
        "revisions": [{"revision": 1, "image_digest": "sha256:fixture", "created": CREATED}]
    });
    templates.insert(name.to_owned(), template.clone());
    Some(Reply::json(201, template))
}
