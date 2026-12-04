//! Wake-on-use evidence and exact machine checks before calling exec.

use futures_util::StreamExt;
use sandbox_interface::{
    Error, ProcessStreamEvent, ProcessStreamOutcome, ProviderRef, SandboxLifecycle,
    SandboxProcesses, SandboxState,
};
use serde_json::{Value, json};

use super::{
    runtime_process_tests::request,
    support::{
        fixture::Fixture,
        resumable::{MACHINE_PATH, observation},
        state::{MACHINE_ID, operation},
        wire::Reply,
    },
};

pub(super) const LOGS_PATH: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/logs?tail=1";

pub(super) fn logged(id: &str, kind: &str, state: &str, trigger: Option<&str>) -> Value {
    let mut event = operation("op_fixture", id, kind, state);
    event["trigger"] = json!(trigger);
    event
}

pub(super) fn logs(fixture: &Fixture, id: &str, entries: &[Value]) {
    fixture.runtime(|runtime| {
        runtime
            .logs
            .insert(id.to_owned(), json!({"machineId":id,"operations":entries}));
    });
}

pub(super) fn one_shot(state: &str) -> Value {
    let mut machine = observation(state, "one_shot");
    machine["autoSuspendAfterSeconds"] = Value::Null;
    machine["deleteAt"] = json!("2026-12-01T12:01:00Z");
    machine["metadata"]["sandbox.deployment"] = json!("fixture-deployment");
    machine
}

async fn runs(fixture: &Fixture) {
    let events = fixture
        .backend()
        .stream_process(request())
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    assert_eq!(
        events.last(),
        Some(&ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::Completed
        ))
    );
    assert!(fixture.captured().iter().all(|row| {
        row.method == "GET" || (row.method == "POST" && row.path.ends_with("/exec"))
    }));
}

pub(super) async fn refuses(fixture: &Fixture, expected: SandboxState) {
    let result = fixture.backend().stream_process(request()).await;
    assert!(matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected));
    assert!(fixture.captured().iter().all(|row| row.method == "GET"));
}

#[tokio::test]
async fn ready_running_proceeds_and_unready_running_returns_creating_without_exec() {
    let fixture = Fixture::start().await;
    runs(&fixture).await;
    let captured = fixture.captured();
    assert_eq!(captured[0].path, MACHINE_PATH);
    assert!(captured.iter().all(|row| row.path != LOGS_PATH));

    let fixture = Fixture::start().await;
    let mut row = fixture.machine(MACHINE_ID);
    row["runtime"]["ready"] = json!(false);
    fixture.put_machine(row);
    refuses(&fixture, SandboxState::Creating).await;
}

#[tokio::test]
async fn manually_suspended_idle_machine_refuses_as_paused_before_exec() {
    let fixture = Fixture::start().await;
    fixture.put_machine(observation("suspended", "idle_auto_pause"));
    logs(
        &fixture,
        MACHINE_ID,
        &[logged(MACHINE_ID, "suspend", "succeeded", None)],
    );
    refuses(&fixture, SandboxState::Paused).await;
    let requests = fixture.captured();
    assert_eq!(
        requests
            .iter()
            .map(|row| row.path.as_str())
            .collect::<Vec<_>>(),
        [MACHINE_PATH, LOGS_PATH]
    );
}

#[tokio::test]
async fn idle_and_memory_pressure_suspend_wake_idle_auto_pause_machines_on_exec() {
    for trigger in ["idle", "memory_pressure"] {
        let fixture = Fixture::start().await;
        fixture.put_machine(observation("suspended", "idle_auto_pause"));
        logs(
            &fixture,
            MACHINE_ID,
            &[logged(MACHINE_ID, "suspend", "succeeded", Some(trigger))],
        );
        runs(&fixture).await;
        assert_eq!(fixture.captured()[1].path, LOGS_PATH);
    }
}

#[tokio::test]
async fn one_shot_memory_pressure_suspend_is_paused_in_inspection_and_inventory_and_wakes_on_exec()
{
    let fixture = Fixture::start().await;
    fixture.put_machine(one_shot("suspended"));
    logs(
        &fixture,
        MACHINE_ID,
        &[logged(
            MACHINE_ID,
            "suspend",
            "succeeded",
            Some("memory_pressure"),
        )],
    );
    let backend = fixture.backend();
    assert_eq!(
        backend
            .inspect_sandbox(ProviderRef::new(MACHINE_ID))
            .await
            .unwrap()
            .state,
        SandboxState::Paused
    );
    let inventory = backend
        .list_managed_sandboxes("fixture-deployment".to_owned())
        .await
        .unwrap();
    assert_eq!(inventory[0].state, SandboxState::Paused);
    runs(&fixture).await;
}

#[tokio::test]
async fn one_shot_suspending_for_memory_pressure_refuses_exec_as_paused() {
    let fixture = Fixture::start().await;
    fixture.put_machine(one_shot("suspending"));
    logs(
        &fixture,
        MACHINE_ID,
        &[logged(
            MACHINE_ID,
            "suspend",
            "running",
            Some("memory_pressure"),
        )],
    );
    refuses(&fixture, SandboxState::Paused).await;
}

#[tokio::test]
async fn stopped_or_non_waking_one_shot_fails_without_exec() {
    for (state, trigger) in [
        ("suspended", Some("spend_cap")),
        ("suspended", Some("unknown-trigger")),
        ("suspended", Some("idle")),
        ("suspended", None),
        ("stopped", Some("memory_pressure")),
    ] {
        let fixture = Fixture::start().await;
        fixture.put_machine(one_shot(state));
        logs(
            &fixture,
            MACHINE_ID,
            &[logged(MACHINE_ID, "suspend", "succeeded", trigger)],
        );
        refuses(&fixture, SandboxState::Failed).await;
        assert_eq!(
            fixture.captured().iter().any(|row| row.path == LOGS_PATH),
            state == "suspended"
        );
    }
}

#[tokio::test]
async fn missing_or_failed_operation_log_does_not_prove_a_wake_on_use_suspend() {
    for response in [
        Reply::json(503, json!({"error":{"code":"host_unavailable"}})),
        Reply::json(200, json!({"machineId":MACHINE_ID})),
    ] {
        let fixture = Fixture::start().await;
        fixture.put_machine(one_shot("suspended"));
        fixture.reply_once("GET", LOGS_PATH, response);
        refuses(&fixture, SandboxState::Failed).await;
    }
}

#[tokio::test]
async fn latest_exact_succeeded_suspend_must_prove_the_wake() {
    for latest in [
        logged(MACHINE_ID, "stop", "succeeded", Some("memory_pressure")),
        logged(MACHINE_ID, "suspend", "running", Some("memory_pressure")),
        logged(MACHINE_ID, "suspend", "failed", Some("memory_pressure")),
        logged(
            "m_aaaaaaaaaaaaaaaaaaaaaaaaaa",
            "suspend",
            "succeeded",
            Some("memory_pressure"),
        ),
    ] {
        let fixture = Fixture::start().await;
        fixture.put_machine(one_shot("suspended"));
        logs(
            &fixture,
            MACHINE_ID,
            &[
                logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure")),
                latest,
            ],
        );
        refuses(&fixture, SandboxState::Failed).await;
    }
}

#[tokio::test]
async fn root_and_invalid_guest_users_fail_closed_before_exec() {
    for guest in ["root", "invalid account"] {
        let fixture = Fixture::start().await;
        let mut machine = fixture.machine(MACHINE_ID);
        machine["guestUser"] = json!(guest);
        fixture.put_machine(machine);
        let result = fixture.backend().stream_process(request()).await;
        assert!(matches!(result, Err(Error::Internal(_))));
        assert_eq!(fixture.captured().len(), 1);
    }
}

#[tokio::test]
async fn dev_login_user_reaches_bootstrap_and_loader_commands() {
    let fixture = Fixture::start().await;
    let mut machine = fixture.machine(MACHINE_ID);
    machine["guestUser"] = json!("dev");
    fixture.put_machine(machine);
    runs(&fixture).await;
    for request in fixture
        .captured()
        .into_iter()
        .filter(|row| row.path.ends_with("/exec"))
    {
        assert!(request.body["cmd"].as_str().unwrap().contains(" dev "));
    }
}
