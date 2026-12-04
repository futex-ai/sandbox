//! Test-only lease records and exec replies for the exact embedded helper.

use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    port_routes::PortState,
    runtime_routes,
    wire::{CapturedRequest, Reply},
};

const SOURCE: &str = include_str!("../../../src/trusted_runtime/helpers/port_tokens.py");

pub(crate) struct StoredToken {
    pub(crate) publication: String,
    pub(crate) token: String,
}

pub(crate) struct Lease {
    pub(crate) owner: String,
    pub(crate) active: bool,
}

#[derive(Default)]
pub(crate) struct Record {
    pub(crate) stored: Option<StoredToken>,
    pub(crate) lease: Option<Lease>,
}

#[derive(Default)]
pub(crate) struct TokenState {
    pub(crate) records: BTreeMap<(String, u16), Record>,
    pub(crate) actions: Vec<String>,
    pub(crate) winner_on_store: Option<StoredToken>,
}

#[derive(Deserialize)]
struct Manifest {
    port: u16,
    owner: String,
    publication: Option<String>,
    token: Option<String>,
}

pub(super) fn exec(
    state: &mut PortState,
    request: &CapturedRequest,
    machine: &str,
    controller: &str,
    command: &str,
) -> Reply {
    let prefix = "/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S ";
    let command_args = command.strip_prefix(prefix).unwrap();
    let (loader, args) = command_args.split_once("' ").unwrap();
    let loader = loader
        .strip_prefix("-c 'import base64;exec(base64.b64decode(\"")
        .unwrap();
    let loader = loader.strip_suffix("\"))").unwrap();
    assert_eq!(
        STANDARD.decode(loader).unwrap(),
        include_bytes!(
            "../../../../sandbox-runtime-assets/src/trusted_runtime/helpers/image_loader.py"
        )
    );
    let args = args.split_whitespace().collect::<Vec<_>>();
    let [source, "port_token_entry", action, user, state_root] = args.as_slice() else {
        panic!("invalid token helper arguments");
    };
    assert_eq!(STANDARD.decode(source).unwrap(), SOURCE.as_bytes());
    let action = String::from_utf8(STANDARD.decode(action).unwrap()).unwrap();
    assert_eq!(STANDARD.decode(user).unwrap(), controller.as_bytes());
    assert_eq!(
        STANDARD.decode(state_root).unwrap(),
        b"/data/.sandbox-instabox"
    );
    let input = STANDARD
        .decode(request.body["stdin"].as_str().unwrap())
        .unwrap();
    let raw: Value = serde_json::from_slice(&input).unwrap();
    let data: Manifest = serde_json::from_slice(&input).unwrap();
    let mut keys = raw
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>();
    keys.sort_unstable();
    let expected = match action.as_str() {
        "claim" => &["owner", "port", "publication"][..],
        "store" => &["owner", "port", "publication", "token"][..],
        "release" => &["owner", "port"][..],
        _ => panic!("invalid token helper action"),
    };
    assert_eq!(keys, expected);
    assert!((1024..=65535).contains(&data.port) && !matches!(data.port, 5901 | 6768));
    assert_eq!(data.owner.len(), 32);
    assert!(
        data.owner
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    );
    assert!(!command.contains("ibp_") && !command.contains(&data.owner));
    if let Some(token) = &data.token {
        assert!(!command.contains(token));
        assert!(!command.contains(&STANDARD.encode(token)));
    }
    state.tokens.actions.push(action.clone());
    let reply = apply(state, machine, &action, data);
    let mut output = runtime_routes::exit(0);
    output["stdout"] = json!(reply.to_string());
    Reply::json(200, output)
}

fn apply(state: &mut PortState, machine: &str, action: &str, data: Manifest) -> Value {
    let key = (machine.to_owned(), data.port);
    if action == "store"
        && let Some(winner) = state.tokens.winner_on_store.take()
    {
        state.install(machine, data.port, &winner.publication, "private");
        state.tokens.records.insert(
            key.clone(),
            Record {
                stored: Some(winner),
                lease: None,
            },
        );
    }
    let record = state.tokens.records.entry(key.clone()).or_default();
    let own_lease = record
        .lease
        .as_ref()
        .is_some_and(|lease| lease.owner == data.owner);
    match action {
        "claim" => {
            if let Some(stored) = &record.stored
                && data.publication.as_ref() == Some(&stored.publication)
            {
                if own_lease {
                    record.lease = None;
                }
                return json!({"state": "current", "token": stored.token});
            }
            if !own_lease && record.lease.as_ref().is_some_and(|lease| lease.active) {
                return json!({"state": "leased"});
            }
            record.lease = Some(Lease {
                owner: data.owner,
                active: true,
            });
            let publication = record.stored.as_ref().map(|stored| &stored.publication);
            json!({"state": "acquired", "publication": publication})
        }
        "store" if own_lease => {
            record.stored = Some(StoredToken {
                publication: data.publication.unwrap(),
                token: data.token.unwrap(),
            });
            record.lease = None;
            json!({"state": "stored"})
        }
        "store" => json!({"state": "lost"}),
        "release" => {
            if own_lease {
                record.lease = None;
            }
            if record.stored.is_none() && record.lease.is_none() {
                state.tokens.records.remove(&key);
            }
            json!({"state": "released"})
        }
        _ => panic!("invalid token helper action"),
    }
}
