//! Provider suspend causes in machine inspection.

use sandbox_interface::{Error, ProviderRef, SandboxLifecycle, SandboxState};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    requests::OTHER_ID,
    resumable::{MACHINE_LOGS_PATH, call_targets, machine_reads, observation, suspend_operation},
    state::{MACHINE_ID, provider_error},
    wire::Reply,
};

#[tokio::test]
async fn one_shot_inspection_uses_the_newest_suspend_trigger() {
    use SandboxState::{Creating, Failed, Paused};

    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let target = ProviderRef::new(MACHINE_ID);
    let cases = [
        (
            "newest memory pressure",
            "suspended",
            vec![
                suspend_operation(Some("spend_cap")),
                suspend_operation(Some("memory_pressure")),
                json!({"type": "future_operation", "state": "future_state", "trigger": "admin"}),
            ],
            Paused,
        ),
        (
            "idle",
            "suspended",
            vec![suspend_operation(Some("idle"))],
            Paused,
        ),
        (
            "suspending under memory pressure",
            "suspending",
            vec![json!({"type": "suspend", "state": "running", "trigger": "memory_pressure"})],
            Paused,
        ),
        (
            "resuming after memory pressure",
            "resuming",
            vec![
                suspend_operation(Some("memory_pressure")),
                json!({"type": "resume", "state": "running", "trigger": "request"}),
            ],
            Creating,
        ),
        (
            "newest suspend has no trigger",
            "suspended",
            vec![
                suspend_operation(Some("memory_pressure")),
                suspend_operation(None),
            ],
            Failed,
        ),
        (
            "newest suspend is a spend cap",
            "suspended",
            vec![
                suspend_operation(Some("idle")),
                suspend_operation(Some("spend_cap")),
            ],
            Failed,
        ),
        (
            "unknown trigger",
            "suspended",
            vec![suspend_operation(Some("future_trigger"))],
            Failed,
        ),
        (
            "unreadable trigger",
            "suspended",
            vec![json!({"type": "suspend", "state": "succeeded", "trigger": 17})],
            Failed,
        ),
        (
            "no suspend in history",
            "suspended",
            vec![json!({"type": "resume", "state": "succeeded", "trigger": "idle"})],
            Failed,
        ),
    ];
    let mut missing_deadline = observation("suspended", "one_shot");
    missing_deadline.as_object_mut().unwrap().remove("deleteAt");
    let observations = cases
        .into_iter()
        .map(|(case, state, history, expected)| {
            (
                case,
                observation(state, "one_shot"),
                history,
                expected,
                true,
            )
        })
        .chain([
            (
                "missing deadline",
                missing_deadline,
                vec![suspend_operation(Some("idle"))],
                Failed,
                false,
            ),
            (
                "idle auto-pause",
                observation("suspended", "idle_auto_pause"),
                vec![],
                Paused,
                false,
            ),
            (
                "stopping",
                observation("stopping", "one_shot"),
                vec![],
                Failed,
                false,
            ),
            (
                "stopped",
                observation("stopped", "one_shot"),
                vec![],
                Failed,
                false,
            ),
            (
                "error",
                observation("error", "one_shot"),
                vec![],
                Failed,
                false,
            ),
        ]);
    let mut mismatches = Vec::new();
    for (case, machine, operations, expected, read_history) in observations {
        fixture.put_machine(machine);
        fixture.set_machine_operations(MACHINE_ID, operations);
        let before = fixture.captured().len();
        let result = backend.inspect_sandbox(target.clone()).await;
        let calls = fixture.captured();
        let targets = call_targets(&calls[before..]);
        if !matches!(result, Ok(ref row) if row.provider_ref == target && row.state == expected)
            || targets != machine_reads(read_history)
        {
            mismatches.push(format!(
                "{case}: expected {expected:?} and {:?}, got {result:?} and {targets:?}",
                machine_reads(read_history)
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn failed_suspend_history_reads_are_retryable() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("suspended", "one_shot"));
    let backend = fixture.backend();
    let mut mismatches = Vec::new();
    for (case, reply) in [
        (
            "provider unavailable",
            provider_error(503, "host_unavailable", true, None, None),
        ),
        (
            "logs absent",
            provider_error(404, "not_found", false, None, None),
        ),
        (
            "scope missing",
            provider_error(403, "missing_scope", false, None, None),
        ),
        (
            "wrong machine",
            Reply::json(
                200,
                json!({"machineId": OTHER_ID, "operations": [suspend_operation(Some("idle"))]}),
            ),
        ),
        (
            "invalid list",
            Reply::json(
                200,
                json!({"machineId": MACHINE_ID, "operations": "unreadable"}),
            ),
        ),
    ] {
        fixture.reply_once("GET", MACHINE_LOGS_PATH, reply);
        let before = fixture.captured().len();
        let result = backend.inspect_sandbox(ProviderRef::new(MACHINE_ID)).await;
        let calls = fixture.captured();
        let targets = call_targets(&calls[before..]);
        if !matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend")
            || targets != machine_reads(true)
        {
            mismatches.push(format!(
                "{case}: expected BackendUnavailable, got {result:?} and {targets:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
