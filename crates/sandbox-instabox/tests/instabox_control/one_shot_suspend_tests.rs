//! Provider suspend causes in machine inspection.

use sandbox_interface::{ProviderRef, SandboxLifecycle, SandboxState};
use serde_json::json;

use super::{
    runtime_access_tests::{LOGS_PATH, logged, logs},
    support::{
        fixture::Fixture,
        requests::OTHER_ID,
        resumable::{call_targets, machine_reads, observation},
        state::{MACHINE_ID, provider_error},
        wire::Reply,
    },
};

#[tokio::test]
async fn one_shot_inspection_uses_the_latest_operation_for_wake_evidence() {
    use SandboxState::{Creating, Failed, Paused};

    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let target = ProviderRef::new(MACHINE_ID);
    let mut unreadable_trigger = logged(MACHINE_ID, "suspend", "succeeded", None);
    unreadable_trigger["trigger"] = json!(17);
    let cases = [
        (
            "a newer operation follows the memory-pressure suspend",
            "suspended",
            vec![
                logged(MACHINE_ID, "suspend", "succeeded", Some("spend_cap")),
                logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure")),
                logged(MACHINE_ID, "future_operation", "succeeded", Some("admin")),
            ],
            Failed,
        ),
        (
            "idle",
            "suspended",
            vec![logged(MACHINE_ID, "suspend", "succeeded", Some("idle"))],
            Failed,
        ),
        (
            "suspending under memory pressure",
            "suspending",
            vec![logged(
                MACHINE_ID,
                "suspend",
                "running",
                Some("memory_pressure"),
            )],
            Paused,
        ),
        (
            "resuming after memory pressure",
            "resuming",
            vec![
                logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure")),
                logged(MACHINE_ID, "resume", "running", Some("request")),
            ],
            Creating,
        ),
        (
            "newest suspend has no trigger",
            "suspended",
            vec![
                logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure")),
                logged(MACHINE_ID, "suspend", "succeeded", None),
            ],
            Failed,
        ),
        (
            "newest suspend is a spend cap",
            "suspended",
            vec![
                logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure")),
                logged(MACHINE_ID, "suspend", "succeeded", Some("spend_cap")),
            ],
            Failed,
        ),
        (
            "unknown trigger",
            "suspended",
            vec![logged(
                MACHINE_ID,
                "suspend",
                "succeeded",
                Some("future_trigger"),
            )],
            Failed,
        ),
        (
            "unreadable trigger",
            "suspended",
            vec![unreadable_trigger],
            Failed,
        ),
        (
            "no suspend in history",
            "suspended",
            vec![logged(MACHINE_ID, "resume", "succeeded", Some("idle"))],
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
                vec![logged(
                    MACHINE_ID,
                    "suspend",
                    "succeeded",
                    Some("memory_pressure"),
                )],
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
        logs(&fixture, MACHINE_ID, &operations);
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
async fn failed_or_foreign_suspend_history_reports_a_failed_one_shot() {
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
                json!({
                    "machineId": OTHER_ID,
                    "operations": [logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure"))],
                }),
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
        fixture.reply_once("GET", LOGS_PATH, reply);
        let before = fixture.captured().len();
        let result = backend.inspect_sandbox(ProviderRef::new(MACHINE_ID)).await;
        let calls = fixture.captured();
        let targets = call_targets(&calls[before..]);
        if !matches!(result, Ok(ref row) if row.provider_ref.as_str() == MACHINE_ID
            && row.state == SandboxState::Failed)
            || targets != machine_reads(true)
        {
            mismatches.push(format!(
                "{case}: expected Failed, got {result:?} and {targets:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
