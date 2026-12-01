//! Isolated fixtures and one-shot response overrides.

use std::collections::{BTreeMap, VecDeque};

use serde_json::{Value, json};

use super::wire::{CapturedRequest, Reply};

pub(crate) const MACHINE_ID: &str = "m_abcdefghijklmnopqrstuvwxyz";
pub(crate) const MACHINE_NAME: &str = "fixture-machine";
pub(crate) const OPERATION_ID: &str = "op_fixture-operation";
pub(crate) const SNAPSHOT_ID: &str = "sn_abcdefghijklmnopqrstuvwxyz";

/// Response for the next request with this method and exact target.
pub(super) struct Override {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) reply: Reply,
}

/// Fake account data and captured requests.
pub(super) struct State {
    pub(super) requests: Vec<CapturedRequest>,
    pub(super) overrides: VecDeque<Override>,
    pub(super) machines: BTreeMap<String, Value>,
    pub(super) operations: BTreeMap<String, Value>,
}

impl Default for State {
    fn default() -> Self {
        let machine = machine();
        let operation = json!({
            "id": OPERATION_ID,
            "machineId": MACHINE_ID,
            "type": "create",
            "state": "succeeded",
            "error": null,
            "createdAt": "2026-12-01T12:00:00Z",
            "updatedAt": "2026-12-01T12:00:01Z",
            "machine": machine,
        });
        Self {
            requests: Vec::new(),
            overrides: VecDeque::new(),
            machines: BTreeMap::from([(MACHINE_ID.to_owned(), machine)]),
            operations: BTreeMap::from([(OPERATION_ID.to_owned(), operation)]),
        }
    }
}

fn machine() -> Value {
    json!({
        "id": MACHINE_ID,
        "name": MACHINE_NAME,
        "desiredState": "running",
        "state": "running",
        "revision": 1,
        "operationId": null,
        "template": {"id": "fixture-template", "version": "v1", "digest": "sha256:fixture"},
        "snapshot": {"id": SNAPSHOT_ID},
        "spec": {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
        "storage": {"sizeGiB": 20, "mountPath": "/data", "persistent": true, "synced": true},
        "runtime": {"ready": true, "processesPreserved": false},
        "autoSuspendAfterSeconds": 1800,
        "maxRunMinutes": -1,
        "runStartedAt": "2026-12-01T12:00:01Z",
        "cooldownUntil": null,
        "metadata": {"sandbox.deployment": "fixture-deployment"},
        "vault": false,
        "guestUser": "user",
        "orgId": "fixture-org",
        "createdAt": "2026-12-01T12:00:00Z",
        "updatedAt": "2026-12-01T12:00:01Z",
    })
}

pub(super) fn error(status: u16, code: &str) -> Reply {
    Reply::json(
        status,
        json!({"error": {
            "code": code,
            "message": "fixture rejection",
            "requestId": "fixture-request",
            "retryable": false,
            "operationId": null,
        }}),
    )
}
