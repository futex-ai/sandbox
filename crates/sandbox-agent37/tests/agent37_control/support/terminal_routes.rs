//! Fake pinned terminal actions over the production exec wire.

use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::TerminalState;
use serde_json::{Value, json};

use super::{
    runtime_routes::finished, runtime_state::RuntimeState, terminal_transfers, wire::Reply,
};

pub(crate) const STORAGE: &str = "/var/lib/sandbox-runtime/terminals";
pub(crate) const SCHEMA: &str = "sandbox-terminal-identity-v1";
pub(crate) const BOOT: &str = "00000000-0000-0000-0000-000000000001";
pub(crate) const PID: u32 = 42;
pub(crate) const START: &str = "12345";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TerminalAction {
    Init,
    Identity,
    Supervise,
    CheckTools,
    InputKey,
    StageInput,
    Input,
    Read,
    Close,
    RestoreCleanup,
}

pub(crate) struct Terminal {
    pub(crate) record: Value,
    pub(crate) state: TerminalState,
    pub(crate) transcript: Option<Vec<u8>>,
    limit: usize,
}

pub(crate) struct Terminals {
    pub(crate) records: BTreeMap<(String, String), Terminal>,
    pub(crate) boot: String,
    pub(crate) identities_before_publish: usize,
    pub(crate) input_chunks: Vec<(usize, usize)>,
    pub(crate) inputs: Vec<Vec<u8>>,
    pub(crate) input_budgets: Vec<u64>,
    pub(crate) positional_export: bool,
}

impl Default for Terminals {
    fn default() -> Self {
        Self {
            records: BTreeMap::new(),
            boot: BOOT.to_owned(),
            identities_before_publish: 0,
            input_chunks: Vec::new(),
            inputs: Vec::new(),
            input_budgets: Vec::new(),
            positional_export: false,
        }
    }
}

impl Terminals {
    pub(super) fn remove_instance(&mut self, instance: &str) {
        self.records.retain(|(id, _), _| id != instance);
    }
}

pub(super) fn parse(source: &str, args: &[String]) -> Option<TerminalAction> {
    if source.contains("def check_terminal_tools(") {
        return Some(TerminalAction::CheckTools);
    }
    if source.contains("def stage_terminal_input(") {
        return Some(if args.first().is_some_and(|mode| mode == "key") {
            TerminalAction::InputKey
        } else {
            TerminalAction::StageInput
        });
    }
    (args.get(5)?.as_str() == "terminal-supervise").then_some(TerminalAction::Supervise)
}

pub(super) fn wrapped_action(
    source: &str,
    args: &[String],
) -> Option<(TerminalAction, Vec<String>)> {
    if !source.contains("def terminal_action(") {
        return None;
    }
    let budget = args[0].parse::<u64>().unwrap();
    let loader = include_bytes!("../../../src/trusted_runtime/helpers/loader.py");
    assert_eq!(STANDARD.decode(&args[2]).unwrap(), loader);
    let inner = &args[3..];
    let (action, lock) = match inner[5].as_str() {
        "terminal-init" => (TerminalAction::Init, "shared"),
        "terminal-identity" => (TerminalAction::Identity, "shared"),
        "terminal-input" => (TerminalAction::Input, "shared"),
        "terminal-close" => (TerminalAction::Close, "shared"),
        "read" => (TerminalAction::Read, "none"),
        "terminal-restore-cleanup" => (TerminalAction::RestoreCleanup, "none"),
        _ => panic!("unknown collected terminal action"),
    };
    assert_eq!(args[1], lock);
    assert!((1..300_000).contains(&budget));
    if action == TerminalAction::Input {
        assert!(inner[6].parse::<u64>().unwrap() < budget);
    }
    Some((action, inner.to_vec()))
}

pub(super) fn apply(
    state: &mut RuntimeState,
    instance: &str,
    action: TerminalAction,
    args: &[String],
) -> Reply {
    let operation = match action {
        TerminalAction::CheckTools => {
            assert!(
                args == ["sandbox-workload", "/bin/bash"]
                    || args == ["", "/usr/bin/pkill", "/usr/bin/pgrep"]
            );
            return finished(0, "");
        }
        TerminalAction::InputKey => return terminal_transfers::create_key(state, args),
        TerminalAction::StageInput => return terminal_transfers::stage_input(state, args),
        TerminalAction::Init => "terminal_init",
        TerminalAction::Identity => "terminal_identity",
        TerminalAction::Supervise => "terminal_supervise",
        TerminalAction::Input => "terminal_input",
        TerminalAction::Read => "read",
        TerminalAction::Close => "terminal_close",
        TerminalAction::RestoreCleanup => "terminal_restore_cleanup",
    };

    let extra = match action {
        TerminalAction::Input => 2,
        TerminalAction::Supervise => 1,
        _ => 0,
    };
    assert_eq!(args.len(), 6 + extra);
    let attempt = &args[3];
    let staged = state.attempts.get_mut(attempt).unwrap();
    assert_eq!(staged.digest.as_deref(), Some(args[4].as_str()));
    let manifest = staged.manifest.clone().unwrap();
    assert_eq!(manifest["operation"], operation);
    let terminals = &mut state.terminals;

    match action {
        TerminalAction::Init => finished(0, ""),
        TerminalAction::Supervise => {
            let reply = launch(terminals, instance, &manifest, &args[6]);
            state.attempts.remove(attempt);
            reply
        }
        TerminalAction::Identity => identity(terminals, instance, &manifest),
        TerminalAction::Input => {
            let budget = args[6].parse::<u64>().unwrap();
            assert_eq!(args[6], budget.to_string());
            assert!((1..=27_000).contains(&budget));
            terminals.input_budgets.push(budget);
            terminal_transfers::deliver(
                terminals,
                instance,
                &manifest,
                &mut staged.terminal,
                &args[7],
            )
        }
        TerminalAction::Read => {
            terminal_transfers::export(terminals, instance, attempt, &manifest, &mut staged.files)
        }
        TerminalAction::Close => close(terminals, instance, &manifest),
        TerminalAction::RestoreCleanup => {
            assert_eq!(
                manifest["drive_directory"],
                "/var/lib/sandbox-runtime/no-drive-data"
            );
            assert_eq!(
                manifest["drive_mount"],
                "/var/lib/sandbox-runtime/no-drive-mount"
            );
            terminals.remove_instance(instance);
            finished(0, "")
        }
        TerminalAction::CheckTools | TerminalAction::InputKey | TerminalAction::StageInput => {
            unreachable!()
        }
    }
}

pub(super) fn key(instance: &str, terminal_id: &str) -> (String, String) {
    (instance.to_owned(), terminal_id.to_owned())
}

pub(super) fn manifest_key(instance: &str, manifest: &Value) -> (String, String) {
    key(instance, manifest["terminal_id"].as_str().unwrap())
}

fn launch(terminals: &mut Terminals, instance: &str, manifest: &Value, tag: &str) -> Reply {
    let key = manifest_key(instance, manifest);
    assert_eq!(
        tag,
        format!("{}{}", manifest["tag_prefix"].as_str().unwrap(), key.1)
    );
    let terminal = Terminal {
        record: json!({
            "schema": SCHEMA, "pid": PID, "start": START, "boot_id": terminals.boot,
            "terminal_id": key.1, "operation_id": manifest["operation_id"], "tag": tag
        }),
        state: TerminalState::Ready,
        transcript: Some(Vec::new()),
        limit: manifest["log_limit"].as_u64().unwrap().try_into().unwrap(),
    };
    assert!(
        terminals.records.insert(key, terminal).is_none(),
        "duplicate launch"
    );
    Reply::json(200, json!({"pid": PID}))
}

fn identity(terminals: &mut Terminals, instance: &str, manifest: &Value) -> Reply {
    let Some(terminal) = terminals.records.get(&manifest_key(instance, manifest)) else {
        return finished(44, "");
    };
    if terminals.identities_before_publish > 0 {
        terminals.identities_before_publish -= 1;
        return finished(44, "");
    }
    if !terminal.matches(manifest)
        || manifest
            .get("operation_id")
            .is_some_and(|operation| *operation != terminal.record["operation_id"])
    {
        return finished(49, "");
    }
    let mut record = terminal.record.clone();
    record["state"] = json!(terminal.reported_state(&terminals.boot));
    finished(0, &format!("{record}\n"))
}

fn close(terminals: &mut Terminals, instance: &str, manifest: &Value) -> Reply {
    let Some(terminal) = terminals.records.get_mut(&manifest_key(instance, manifest)) else {
        return finished(44, "");
    };
    assert!(manifest.get("expected").is_some());
    if !terminal.matches(manifest) {
        return finished(49, "");
    }
    if terminal.reported_state(&terminals.boot) == TerminalState::Ready {
        terminal.state = TerminalState::Exited;
    }
    finished(0, "")
}

impl Terminal {
    pub(super) fn matches(&self, manifest: &Value) -> bool {
        let record = &self.record;
        let tag = format!(
            "{}{}",
            manifest["tag_prefix"].as_str().unwrap(),
            record["terminal_id"].as_str().unwrap()
        );
        record["tag"] == tag && manifest.get("expected").is_none_or(|expected| {
            *expected
                == json!({
                    "boot_id": record["boot_id"], "pid": record["pid"], "start": record["start"],
                })
        })
    }

    pub(super) fn reported_state(&self, boot: &str) -> TerminalState {
        if self.record["boot_id"] != boot {
            TerminalState::Exited
        } else {
            self.state
        }
    }

    pub(super) fn append(&mut self, bytes: &[u8]) {
        let transcript = self.transcript.as_mut().unwrap();
        let count = bytes.len().min(self.limit.saturating_sub(transcript.len()));
        transcript.extend_from_slice(&bytes[..count]);
    }
}
