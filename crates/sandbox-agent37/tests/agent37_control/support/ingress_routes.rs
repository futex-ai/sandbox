//! Local control-plane replies for minting embed links.

use std::collections::{BTreeMap, VecDeque};

use serde_json::{Value, json};

use super::{
    API_KEY, CREATED,
    wire::{CapturedRequest, Reply},
};

/// Example embed link token.
pub(crate) const SIGNED_TOKEN: &str = "0123456789abcdef0123456789abcdef01234567";

/// Builds an embed link response with an exact URL, port, and expiration.
pub(crate) fn signed_url_reply(status: u16, url: &str, port: u16, expires_at: u64) -> Reply {
    Reply::json(
        status,
        json!({"url": url, "domain_urls": [], "port": port, "expires_at": expires_at}),
    )
}

/// Serves the signed URL route for a known instance.
pub(super) fn handle(
    instances: &BTreeMap<String, Value>,
    path: &str,
    request: &CapturedRequest,
    replies: &mut VecDeque<Reply>,
) -> Reply {
    let id = path.strip_suffix("/signed-url").unwrap();
    assert_eq!(
        request.headers["authorization"],
        format!("Bearer {API_KEY}")
    );
    assert_eq!(request.headers.get("x-agent37-key"), None);
    if let Some(reply) = replies.pop_front() {
        return reply;
    }
    if !instances.contains_key(id) {
        return Reply::error(404, "not_found");
    }
    let port = u16::try_from(request.body["port"].as_u64().unwrap()).unwrap();
    let ttl = request.body["ttl_seconds"].as_u64().unwrap();
    let url = format!("https://{id}-{port}-{SIGNED_TOKEN}.agent37.app/");
    signed_url_reply(200, &url, port, CREATED + ttl)
}
