//! Fake per-machine port inventory and publication responses.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    fixture::config,
    port_tokens::TokenState,
    state::{State, error},
    wire::{CapturedRequest, Reply},
};

pub(crate) struct PortState {
    pub(crate) enabled: bool,
    pub(crate) routing_domain: String,
    pub(crate) publications: BTreeMap<(String, u16), Value>,
    pub(crate) tokens: TokenState,
    next_publication: u32,
}

impl Default for PortState {
    fn default() -> Self {
        Self {
            enabled: true,
            routing_domain: config("fixture-key")
                .runtime_conventions()
                .routing_domain()
                .to_owned(),
            publications: BTreeMap::new(),
            tokens: TokenState::default(),
            next_publication: 0,
        }
    }
}

impl PortState {
    pub(crate) fn entry(&self, machine: &str, port: u16, id: &str, access: &str) -> Value {
        let suffix = machine.strip_prefix("m_").unwrap();
        json!({
            "id": id,
            "machineId": machine,
            "port": port,
            "name": format!("Port {port}"),
            "url": format!("https://{port}-{suffix}.{}", self.routing_domain),
            "access": access,
            "createdAt": "2026-12-01T12:00:00Z",
            "expiresAt": null,
        })
    }

    pub(crate) fn install(&mut self, machine: &str, port: u16, id: &str, access: &str) {
        let entry = self.entry(machine, port, id, access);
        self.publications.insert((machine.to_owned(), port), entry);
    }
}

pub(super) fn list(state: &State, machine: &str) -> Reply {
    if !state.machines.contains_key(machine) {
        return error(404, "not_found");
    }
    let state = &state.runtime.ports;
    let entries: Vec<_> = state
        .publications
        .iter()
        .filter_map(|((id, _), entry)| (id == machine).then_some(entry))
        .collect();
    Reply::json(200, json!({"enabled": state.enabled, "ports": entries}))
}

pub(super) fn publish(state: &mut State, request: &CapturedRequest, machine: &str) -> Reply {
    if !state.machines.contains_key(machine) {
        return error(404, "not_found");
    }
    let state = &mut state.runtime.ports;
    if !state.enabled {
        return error(503, "unavailable");
    }
    assert_eq!(request.body["access"], "private");
    assert!(!request.headers.contains_key("idempotency-key"));
    let Some(port) = request.body["port"]
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
    else {
        return error(400, "bad_request");
    };
    if matches!(port, 0..=1023 | 5901 | 6768) {
        return error(400, "bad_request");
    }
    let key = (machine.to_owned(), port);
    let previous = state.publications.get(&key);
    let rotate = request.body["rotateToken"] == true;
    if let Some(previous) = previous {
        if previous["access"] == "public" && rotate {
            return error(400, "bad_request");
        }
        if previous["access"] == "private" && !rotate {
            return Reply::json(200, previous.clone());
        }
    }
    let status = if previous.is_some() { 200 } else { 201 };
    state.next_publication += 1;
    let id = format!("pv-fixture-{}", state.next_publication);
    let token = format!("ibp_fixture-{}", state.next_publication);
    let mut publication = state.entry(machine, port, &id, "private");
    state.publications.insert(key, publication.clone());
    publication["tokenUrl"] = json!(format!(
        "{}?_token={token}",
        publication["url"].as_str().unwrap()
    ));
    publication["token"] = json!(token);
    Reply::json(status, publication)
}
