//! Isolated fixtures and one-shot response overrides.

use std::collections::{BTreeMap, VecDeque};

use serde_json::{Value, json};

use super::{
    runtime_state::RuntimeState,
    wire::{CapturedRequest, Reply},
};

pub(crate) const MACHINE_ID: &str = "m_abcdefghijklmnopqrstuvwxyz";
pub(crate) const MACHINE_NAME: &str = "fixture-machine";
pub(crate) const OPERATION_ID: &str = "op_fixture-operation";
pub(crate) const SNAPSHOT_ID: &str = "sn_abcdefghijklmnopqrstuvwxyz";

/// Response for the next request with this method and exact target.
pub(super) struct Override {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) command_suffix: Option<&'static str>,
    pub(super) reply: Reply,
    pub(super) dispatch: bool,
}

/// Fake account data and captured requests.
#[derive(Default)]
pub(super) struct State {
    pub(super) requests: Vec<CapturedRequest>,
    pub(super) overrides: VecDeque<Override>,
    pub(super) machines: BTreeMap<String, Value>,
    pub(super) operations: BTreeMap<String, VecDeque<Value>>,
    pub(super) page_size: Option<usize>,
    pub(super) resume_processes_preserved: Option<bool>,
    pub(super) snapshots: Vec<Value>,
    pub(super) snapshot_completion: Option<&'static str>,
    pub(super) runtime: RuntimeState,
    next_machine: usize,
    next_operation: usize,
    next_snapshot: usize,
}

impl State {
    pub(super) fn seeded() -> Self {
        let mut machine = machine(
            MACHINE_ID,
            MACHINE_NAME,
            json!({"sandbox.deployment": "fixture-deployment"}),
        );
        machine["snapshot"] = json!({"id": SNAPSHOT_ID});
        let mut operation = operation(OPERATION_ID, MACHINE_ID, "create", "succeeded");
        operation["machine"] = machine.clone();
        Self {
            machines: BTreeMap::from([(MACHINE_ID.to_owned(), machine)]),
            operations: BTreeMap::from([(OPERATION_ID.to_owned(), VecDeque::from([operation]))]),
            ..Default::default()
        }
    }

    pub(super) fn allocate_machine(&mut self) -> String {
        self.next_machine += 1;
        numbered_id("m", self.next_machine)
    }

    pub(super) fn allocate_operation(&mut self, kind: &str) -> String {
        self.next_operation += 1;
        format!("op_fixture-{kind}-{}", self.next_operation)
    }

    pub(super) fn allocate_snapshot(&mut self) -> String {
        self.next_snapshot += 1;
        numbered_id("sn", self.next_snapshot)
    }
}

fn numbered_id(prefix: &str, mut number: usize) -> String {
    let mut suffix = [b'a'; 26];
    let alphabet = b"abcdefghijklmnopqrstuvwxyz234567";
    for digit in suffix.iter_mut().rev() {
        *digit = alphabet[number % 32];
        number /= 32;
    }
    format!("{prefix}_{}", std::str::from_utf8(&suffix).unwrap())
}

/// Builds one machine with the required provider response fields.
pub(crate) fn machine(id: &str, name: &str, metadata: Value) -> Value {
    json!({
        "id": id,
        "name": name,
        "desiredState": "running",
        "state": "running",
        "revision": 1,
        "operationId": null,
        "template": {"id": "fixture-template", "version": "v1", "digest": "sha256:fixture"},
        "spec": {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
        "storage": {"sizeGiB": 20, "mountPath": "/data", "persistent": true, "synced": true},
        "runtime": {"ready": true, "processesPreserved": false},
        "autoSuspendAfterSeconds": 1800,
        "maxRunMinutes": -1,
        "runStartedAt": "2026-12-01T12:00:01Z",
        "cooldownUntil": null,
        "metadata": metadata,
        "vault": false,
        "guestUser": "user",
        "orgId": "fixture-org",
        "createdAt": "2026-12-01T12:00:00Z",
        "updatedAt": "2026-12-01T12:00:01Z",
    })
}

/// Builds an operation with the minimum provider response fields.
pub(crate) fn operation(id: &str, machine_id: &str, kind: &str, state: &str) -> Value {
    json!({
        "id": id, "machineId": machine_id, "type": kind, "state": state,
        "error": null, "createdAt": "2026-12-01T12:00:00Z", "updatedAt": "2026-12-01T12:00:01Z",
    })
}

/// Builds an error envelope with optional conflict and retry fields.
pub(crate) fn provider_error(
    status: u16,
    code: &str,
    retryable: bool,
    retry_after_seconds: Option<u64>,
    operation_id: Option<&str>,
) -> Reply {
    let mut body = json!({"error": {
        "code": code, "message": "fixture rejection", "requestId": "fixture-request",
        "retryable": retryable, "operationId": operation_id,
    }});
    if let Some(seconds) = retry_after_seconds {
        body["error"]["retryAfterSeconds"] = json!(seconds);
    }
    Reply::json(status, body)
}

pub(super) fn error(status: u16, code: &str) -> Reply {
    provider_error(status, code, false, None, None)
}
