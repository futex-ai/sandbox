//! Durable terminal records and transcript behavior for the local Boat fixture.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    runtime_routes::{digest, finished, stage},
    runtime_state::RuntimeState,
    wire::{CapturedRequest, Reply},
};

pub const STORAGE: &str = "/var/lib/sandbox-boat/terminals";
pub const BOOT: &str = "00000000-0000-0000-0000-000000000001";
pub const PID: u32 = 42;
pub const START: &str = "12345";
const SCHEMA: &str = "sandbox-boat-terminal-identity-v1";

pub struct Terminals {
    pub init_reply: Option<Reply>,
    pub records: BTreeMap<(String, String), Value>,
    pub boot: String,
    pub launches: usize,
    pub launch_reply: Option<Reply>,
    pub identity_reply: Option<Reply>,
    pub identities_before_publish: usize,
    pub input_reply: Option<Reply>,
    pub input_conflict: bool,
    pub input_expired: bool,
    pub cleanup_reply: Option<Reply>,
    pub inputs: Vec<Vec<u8>>,
}

impl Default for Terminals {
    fn default() -> Self {
        Self {
            init_reply: None,
            records: BTreeMap::new(),
            boot: BOOT.to_owned(),
            launches: 0,
            launch_reply: None,
            identity_reply: None,
            identities_before_publish: 0,
            input_reply: None,
            input_conflict: false,
            input_expired: false,
            cleanup_reply: None,
            inputs: Vec::new(),
        }
    }
}

pub(super) fn handle(
    state: &mut RuntimeState,
    request: &CapturedRequest,
    path: &str,
) -> Option<Reply> {
    if request.method != "POST" {
        return None;
    }
    let sandbox = path
        .strip_suffix("/commands")?
        .strip_prefix("/api/v1/sandboxes/")?;
    let command = request.body["command"].as_str()?;
    let mut suffix = command.rsplit(' ');
    let last = suffix.next()?;
    let (action, tag, digest) = if request.body["detached"] == true {
        if suffix.next()? != "terminal-supervise" {
            return None;
        }
        ("terminal-supervise", Some(last), suffix.next()?)
    } else if last.starts_with("terminal-") {
        assert_ne!(last, "terminal-input", "terminal input requires a budget");
        (last, None, suffix.next()?)
    } else {
        let action = suffix.next()?;
        if action != "terminal-input" {
            return None;
        }
        let budget_ms = last.parse::<u64>().unwrap();
        let timeout_seconds = request.body["timeoutSeconds"].as_u64().unwrap();
        assert_eq!(last, budget_ms.to_string());
        assert!(budget_ms <= 27_000 && budget_ms < timeout_seconds * 1000);
        (action, None, suffix.next()?)
    };
    assert_eq!(digest.len(), 64);
    let attempt = suffix.next()?;
    let manifest = state.bundles[attempt]["manifest"].clone();
    assert_eq!(manifest["operation"], action.replace('-', "_"));
    assert!(manifest.get("storage").is_none());
    state.actions.push(action.to_owned());
    Some(match action {
        "terminal-init" => state
            .terminals
            .init_reply
            .take()
            .unwrap_or_else(|| finished(0, "")),
        "terminal-supervise" => start(state, sandbox, attempt, &manifest, tag.unwrap()),
        "terminal-identity" => identity(&mut state.terminals, sandbox, &manifest),
        "terminal-input" => input(state, sandbox, attempt, &manifest),
        "terminal-close" => close(&mut state.terminals, sandbox, &manifest),
        "terminal-restore-cleanup" => clean_restored(state, sandbox, &manifest),
        _ => panic!("unexpected terminal action"),
    })
}

fn key(sandbox: &str, manifest: &Value) -> (String, String) {
    (
        sandbox.to_owned(),
        manifest["terminal_id"].as_str().unwrap().to_owned(),
    )
}

fn start(
    state: &mut RuntimeState,
    sandbox: &str,
    attempt: &str,
    manifest: &Value,
    tag: &str,
) -> Reply {
    let identity = key(sandbox, manifest);
    assert_eq!(
        tag,
        format!("{}{}", manifest["tag_prefix"].as_str().unwrap(), identity.1)
    );
    state.terminals.launches += 1;
    let record = json!({
        "schema":SCHEMA, "pid":PID, "start":START, "boot_id":state.terminals.boot,
        "terminal_id": identity.1, "operation_id":manifest["operation_id"], "tag":tag, "state":"ready"
    });
    state
        .files
        .insert(format!("{STORAGE}/{}.log", identity.1), Vec::new());
    state.terminals.records.insert(identity, record);
    state.staging.retain(|path, _| !path.contains(attempt));
    state.terminals.launch_reply.take().unwrap_or_else(|| {
        Reply::json(
            200,
            json!({
                "ok":true,"type":"command.started","success":true,"processId":532,"pid":100
            }),
        )
    })
}

fn expected_matches(manifest: &Value, record: &Value) -> bool {
    manifest.get("expected").is_none_or(|expected| {
        *expected
            == json!({"boot_id":record["boot_id"], "pid":record["pid"], "start":record["start"]})
    })
}

fn ready(state: &Terminals, record: &Value) -> bool {
    record["state"] == "ready" && record["boot_id"] == state.boot
}

fn identity(state: &mut Terminals, sandbox: &str, manifest: &Value) -> Reply {
    if let Some(reply) = state.identity_reply.take() {
        return reply;
    }
    let Some(record) = state.records.get(&key(sandbox, manifest)) else {
        return finished(44, "");
    };
    if state.identities_before_publish > 0 {
        state.identities_before_publish -= 1;
        return finished(44, "");
    }
    if !expected_matches(manifest, record)
        || manifest
            .get("operation_id")
            .is_some_and(|id| *id != record["operation_id"])
    {
        return finished(49, "");
    }
    let mut record = record.clone();
    if record["boot_id"] != state.boot {
        record["state"] = json!("exited");
    }
    finished(0, &format!("{record}\n"))
}

fn input(state: &mut RuntimeState, sandbox: &str, attempt: &str, manifest: &Value) -> Reply {
    let Some(bytes) = state.staging.remove(&stage(attempt, "terminal-input")) else {
        return finished(51, "");
    };
    if bytes.len() as u64 != manifest["expected_size"]
        || digest(&bytes) != manifest["expected_digest"]
    {
        return finished(51, "");
    }
    let key = key(sandbox, manifest);
    let Some(record) = state.terminals.records.get(&key) else {
        return finished(44, "");
    };
    if state.terminals.input_conflict
        || !expected_matches(manifest, record)
        || !ready(&state.terminals, record)
    {
        return finished(49, "");
    }
    if state.terminals.input_expired {
        return finished(53, "");
    }
    let output = state
        .files
        .get_mut(&format!("{STORAGE}/{}.log", key.1))
        .unwrap();
    if bytes == b"printf '%s%s\\n' 'terminal-' 'conformance-ready'\n" {
        output.extend_from_slice(b"terminal-conformance-ready\r\n");
    } else {
        output.extend_from_slice(&bytes);
    }
    state.terminals.inputs.push(bytes);
    state
        .terminals
        .input_reply
        .take()
        .unwrap_or_else(|| finished(0, "{}\n"))
}

fn close(state: &mut Terminals, sandbox: &str, manifest: &Value) -> Reply {
    let Some(record) = state.records.get_mut(&key(sandbox, manifest)) else {
        return finished(44, "");
    };
    if !expected_matches(manifest, record) {
        return finished(49, "");
    }
    record["state"] = json!("exited");
    finished(0, "")
}

fn clean_restored(state: &mut RuntimeState, sandbox: &str, manifest: &Value) -> Reply {
    assert_eq!(manifest["drive_directory"], "/tmp/sandbox-drive");
    assert_eq!(manifest["drive_mount"], "/drives/me");
    if let Some(reply) = state.terminals.cleanup_reply.take() {
        return reply;
    }
    state.terminals.records.retain(|(id, terminal), _| {
        if id != sandbox {
            return true;
        }
        state.files.remove(&format!("{STORAGE}/{terminal}.log"));
        false
    });
    finished(0, "")
}
