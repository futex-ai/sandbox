//! Simulates terminal helper effects from the verified loader bundle and argv.

use std::collections::{BTreeMap, BTreeSet};

use sandbox_interface::FILE_TRANSFER_MAX_BYTES;
use serde_json::{Value, json};

use super::{
    file_actions,
    runtime_routes::{exit, finished},
    runtime_state::RuntimeState,
    wire::{CapturedRequest, Reply, ReplyHold},
};

mod mutations;

pub(crate) const STORAGE: &str = "/data/.sandbox-instabox/terminals";
pub(crate) const BOOT: &str = "00000000-0000-0000-0000-000000000001";
pub(crate) const PID: u32 = 42;
pub(crate) const START: &str = "12345";

const SCHEMA: &str = "sandbox-instabox-terminal-identity-v1";
const ROOT_PYTHON: &str = "/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c ";
pub(crate) const DETACHED: &str =
    "/usr/bin/sudo -n /usr/bin/setsid -f /usr/bin/env -i /usr/bin/python3 -I -S -c ";

#[derive(Default)]
pub(crate) struct Terminals {
    storage: BTreeSet<String>,
    pub(crate) records: BTreeMap<(String, String), Record>,
    pub(crate) boot: Option<&'static str>,
    pub(crate) launches: usize,
    pub(crate) identities_before_publish: usize,
    pub(crate) init_reply: Option<Reply>,
    pub(crate) launch_blocked: Option<Reply>,
    pub(crate) launch_reply: Option<Reply>,
    pub(crate) identity_reply: Option<Reply>,
    pub(crate) identity_record_override: Option<Value>,
    pub(crate) identity_hold: Option<ReplyHold>,
    pub(crate) input_blocked: Option<Reply>,
    pub(crate) input_reply: Option<Reply>,
    pub(crate) input_conflict: bool,
    pub(crate) input_expired: bool,
    pub(crate) tamper_staged_input: bool,
    pub(crate) close_reply: Option<Reply>,
    pub(crate) cleanup_reply: Option<Reply>,
    pub(crate) inputs: Vec<Vec<u8>>,
    /// Machines that received a plain identity request with a terminal selector.
    pub(crate) known_identity_reads: Vec<String>,
}

pub(crate) struct Record {
    pub(crate) wire: Value,
    limit: usize,
}

struct Action<'a> {
    attempt: &'a str,
    digest: &'a str,
    name: &'static str,
    argument: Option<&'a str>,
}

fn action<'a>(words: &[&'a str]) -> Option<Action<'a>> {
    let (attempt, digest, name, argument) = match words {
        [
            ..,
            attempt,
            digest,
            "terminal-supervise",
            tag,
            "<",
            "/dev/null",
            ">",
            "/dev/null",
            "2>&1",
        ] => (*attempt, *digest, "terminal-supervise", Some(*tag)),
        [.., attempt, digest, "terminal-identity", argument] => {
            (*attempt, *digest, "terminal-identity", Some(*argument))
        }
        [.., attempt, digest, "terminal-input", argument] => {
            (*attempt, *digest, "terminal-input", Some(*argument))
        }
        [.., attempt, digest, "terminal-init"] => (*attempt, *digest, "terminal-init", None),
        [.., attempt, digest, "terminal-identity"] => {
            (*attempt, *digest, "terminal-identity", None)
        }
        [.., attempt, digest, "terminal-close"] => (*attempt, *digest, "terminal-close", None),
        [.., attempt, digest, "terminal-restore-cleanup"] => {
            (*attempt, *digest, "terminal-restore-cleanup", None)
        }
        _ => return None,
    };
    Some(Action {
        attempt,
        digest,
        name,
        argument,
    })
}

pub(super) fn handle(
    state: &mut RuntimeState,
    request: &CapturedRequest,
    machine: &str,
    words: &[&str],
) -> Option<Reply> {
    let Action {
        attempt,
        digest,
        name,
        argument,
    } = action(words)?;
    let command = request.body["cmd"].as_str().unwrap();
    let prefix = if name == "terminal-supervise" {
        DETACHED
    } else {
        ROOT_PYTHON
    };
    assert!(command.starts_with(prefix));
    assert!(command.contains(" /data/home/.sandbox-instabox /data/.sandbox-instabox user "));
    if name != "terminal-input" {
        assert!(request.body.get("stdin").is_none());
    }
    state.actions.push(name);
    let prepared = state.attempts.get(attempt)?;
    if prepared.digest.as_deref() != Some(digest) || !prepared.terminal_controller_ancestor {
        return Some(finished(49));
    }
    let manifest = prepared.manifest.clone();
    assert_eq!(manifest["operation"], name.replace('-', "_"));
    Some(match name {
        "terminal-init" => {
            if let Some(reply) = state.terminals.init_reply.take() {
                return Some(reply);
            }
            state.terminals.storage.insert(machine.to_owned());
            finished(0)
        }
        "terminal-supervise" => launch(state, machine, attempt, &manifest, argument.unwrap()),
        "terminal-identity" => {
            let range = argument.map(|argument| read_range(request, argument));
            if range.is_none() && manifest["expected"].is_object() {
                state
                    .terminals
                    .known_identity_reads
                    .push(machine.to_owned());
            }
            identify(state, machine, attempt, &manifest, range)
        }
        "terminal-input" => mutations::input(
            state,
            machine,
            attempt,
            &manifest,
            request,
            argument.unwrap(),
        ),
        "terminal-close" => mutations::close(&mut state.terminals, machine, &manifest),
        "terminal-restore-cleanup" => mutations::restore(state, machine, &manifest),
        _ => unreachable!(),
    })
}

fn read_range(request: &CapturedRequest, argument: &str) -> (u64, usize) {
    let (range, budget) = argument.trim_matches('\'').rsplit_once(':').unwrap();
    let (offset, maximum) = range.split_once(':').unwrap();
    let offset = offset.parse::<u64>().unwrap();
    let maximum = maximum.parse::<usize>().unwrap();
    let budget = budget.parse::<u64>().unwrap();
    assert_eq!(argument, format!("'{offset}:{maximum}:{budget}'"));
    assert!(offset <= FILE_TRANSFER_MAX_BYTES as u64);
    assert!(maximum <= FILE_TRANSFER_MAX_BYTES);
    assert!(budget <= 30_000);
    assert!(budget < request.body["timeoutSeconds"].as_u64().unwrap() * 1000);
    (offset, maximum)
}

fn launch(
    state: &mut RuntimeState,
    machine: &str,
    attempt: &str,
    manifest: &Value,
    tag: &str,
) -> Reply {
    if let Some(reply) = state.terminals.launch_blocked.take() {
        return reply;
    }
    let key = key(machine, manifest);
    assert_eq!(
        tag,
        format!("{}{}", manifest["tag_prefix"].as_str().unwrap(), key.1)
    );
    assert!(state.terminals.storage.contains(machine));
    state.terminals.launches += 1;
    let wire = json!({
        "schema":SCHEMA, "pid":PID, "start":START, "boot_id":boot(&state.terminals),
        "terminal_id":key.1, "operation_id":manifest["operation_id"], "tag":tag, "state":"ready"
    });
    state
        .files
        .contents
        .insert(log_key(machine, &key.1), Vec::new());
    let prior = state.terminals.records.insert(
        key,
        Record {
            wire,
            limit: manifest["log_limit"].as_u64().unwrap() as usize,
        },
    );
    assert!(prior.is_none());
    state.attempts.remove(attempt);
    state
        .terminals
        .launch_reply
        .take()
        .unwrap_or_else(|| finished(0))
}

fn identify(
    state: &mut RuntimeState,
    machine: &str,
    attempt: &str,
    manifest: &Value,
    range: Option<(u64, usize)>,
) -> Reply {
    let terminals = &mut state.terminals;
    terminals.storage.insert(machine.to_owned());
    if let Some(reply) = terminals.identity_reply.take() {
        return reply;
    }
    let key = key(machine, manifest);
    let Some(record) = terminals.records.get(&key) else {
        return finished(44);
    };
    if terminals.identities_before_publish > 0 {
        terminals.identities_before_publish -= 1;
        return finished(44);
    }
    if !matches_selector(manifest, &record.wire)
        || manifest
            .get("operation_id")
            .is_some_and(|id| *id != record.wire["operation_id"])
    {
        return finished(49);
    }
    let mut record = record.wire.clone();
    if record["boot_id"] != boot(terminals) {
        record["state"] = json!("exited");
    }
    let record = terminals.identity_record_override.take().unwrap_or(record);
    let hold = terminals.identity_hold.take();
    let mut stdout = format!("{record}\n");
    if let Some((offset, maximum)) = range {
        match file_actions::export(state, attempt, &log_key(machine, &key.1), offset, maximum) {
            Ok(header) => stdout.push_str(&header),
            Err(code) => return finished(code).held(hold),
        }
    }
    with_stdout(0, &stdout).held(hold)
}

pub(crate) fn with_stdout(code: i32, stdout: &str) -> Reply {
    let mut output = exit(code);
    output["stdout"] = json!(stdout);
    Reply::json(200, output)
}

pub(crate) fn key(machine: &str, manifest: &Value) -> (String, String) {
    (
        machine.to_owned(),
        manifest["terminal_id"].as_str().unwrap().to_owned(),
    )
}

pub(crate) fn log_key(machine: &str, terminal_id: &str) -> (String, String, String) {
    (
        machine.to_owned(),
        STORAGE.to_owned(),
        format!("{terminal_id}.log"),
    )
}

fn matches_selector(manifest: &Value, record: &Value) -> bool {
    let tag = format!(
        "{}{}",
        manifest["tag_prefix"].as_str().unwrap(),
        record["terminal_id"].as_str().unwrap()
    );
    record["tag"] == tag && manifest.get("expected").is_none_or(|expected| {
        *expected
            == json!({"boot_id":record["boot_id"], "pid":record["pid"], "start":record["start"]})
    })
}

fn boot(state: &Terminals) -> &'static str {
    state.boot.unwrap_or(BOOT)
}
