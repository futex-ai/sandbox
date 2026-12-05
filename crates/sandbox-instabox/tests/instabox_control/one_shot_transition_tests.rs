//! Provider suspend causes in inventory, recovery, and explicit transitions.

use sandbox_interface::{
    Error, ProviderRef, SandboxLifecycle, SandboxResumableLifecycle, SandboxState,
};
use serde_json::json;

use super::{
    runtime_access_tests::{LOGS_PATH, logged, logs},
    support::{
        fixture::Fixture,
        one_shot::ONE_SHOT_LIFETIME,
        requests::{CREATE_NAME_PATH, CREATED_ID, RECOVERY_LIST_PATH, create_request},
        resumable::{call_targets, machine_reads, observation},
        state::MACHINE_ID,
    },
};

#[tokio::test]
async fn managed_inventory_reports_an_idle_suspended_one_shot_as_failed() {
    let fixture = Fixture::empty().await;
    let mut machine = observation("suspended", "one_shot");
    machine["metadata"]["sandbox.deployment"] = json!("fixture-deployment");
    fixture.put_machine(machine);
    logs(
        &fixture,
        MACHINE_ID,
        &[logged(MACHINE_ID, "suspend", "succeeded", Some("idle"))],
    );
    let result = fixture
        .backend()
        .list_managed_sandboxes("fixture-deployment".to_owned())
        .await;
    assert!(
        matches!(result.as_deref(), Ok([row]) if row.provider_ref.as_str() == MACHINE_ID
            && row.state == SandboxState::Failed && row.lifetime == Some(ONE_SHOT_LIFETIME)),
        "{result:?}"
    );
    assert_eq!(
        call_targets(&fixture.captured()),
        [
            (
                "GET",
                "/v1/machines?limit=100&metadata=sandbox.deployment%3Afixture-deployment"
            ),
            ("GET", LOGS_PATH),
        ]
    );
}

#[tokio::test]
async fn recovery_reports_a_provider_paused_one_shot_machine() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let mut request = create_request();
    request.lifetime = ONE_SHOT_LIFETIME;
    let created = backend.create_sandbox(request.clone()).await;
    assert!(
        matches!(created, Ok(ref row) if row.provider_ref.as_str() == CREATED_ID
        && row.state == SandboxState::Creating),
        "{created:?}"
    );
    let mut machine = fixture.machine(CREATED_ID);
    machine["state"] = json!("suspended");
    machine["runtime"]["ready"] = json!(false);
    fixture.put_machine(machine);
    logs(
        &fixture,
        CREATED_ID,
        &[logged(
            CREATED_ID,
            "suspend",
            "succeeded",
            Some("memory_pressure"),
        )],
    );
    let result = backend.recover_sandbox_create(request).await;
    assert!(
        matches!(result, Ok(Some(ref row)) if row.provider_ref.as_str() == CREATED_ID
        && row.state == SandboxState::Paused),
        "{result:?}"
    );
    assert_eq!(
        call_targets(&fixture.captured()),
        [
            ("POST", "/v1/machines"),
            ("GET", RECOVERY_LIST_PATH),
            ("GET", CREATE_NAME_PATH),
            ("GET", &format!("/v1/machines/{CREATED_ID}/logs?tail=1")),
        ]
    );
}

#[tokio::test]
async fn one_shot_pause_rejects_every_state_after_one_machine_read() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let target = ProviderRef::new(MACHINE_ID);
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
    let mut mismatches = Vec::new();
    for state in [
        "creating",
        "starting",
        "running",
        "stopping",
        "stopped",
        "suspending",
        "suspended",
        "resuming",
        "deleting",
        "deleted",
        "error",
    ] {
        fixture.put_machine(observation(state, "one_shot"));
        let before = fixture.captured().len();
        let result = backend.pause_sandbox(target.clone()).await;
        let calls = fixture.captured();
        let targets = call_targets(&calls[before..]);
        if !matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend")
            || targets != machine_reads(false)
        {
            mismatches.push(format!("{state}: expected BackendUnavailable after one machine GET, got {result:?} and {targets:?}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn one_shot_resume_reports_the_observed_state_without_mutation() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let target = ProviderRef::new(MACHINE_ID);
    let mut mismatches = Vec::new();
    for (case, state, entries, expected, read_history) in [
        (
            "host suspension",
            "suspended",
            vec![logged(
                MACHINE_ID,
                "suspend",
                "succeeded",
                Some("memory_pressure"),
            )],
            SandboxState::Paused,
            true,
        ),
        (
            "resume after an idle suspend",
            "resuming",
            vec![logged(MACHINE_ID, "suspend", "succeeded", Some("idle"))],
            SandboxState::Failed,
            true,
        ),
        (
            "resume by use after host suspension",
            "resuming",
            vec![
                logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure")),
                logged(MACHINE_ID, "resume", "running", Some("request")),
            ],
            SandboxState::Creating,
            true,
        ),
        (
            "spend cap",
            "suspended",
            vec![logged(
                MACHINE_ID,
                "suspend",
                "succeeded",
                Some("spend_cap"),
            )],
            SandboxState::Failed,
            true,
        ),
        (
            "stopped after host suspension",
            "stopped",
            vec![logged(
                MACHINE_ID,
                "suspend",
                "succeeded",
                Some("memory_pressure"),
            )],
            SandboxState::Failed,
            false,
        ),
    ] {
        fixture.put_machine(observation(state, "one_shot"));
        logs(&fixture, MACHINE_ID, &entries);
        let before = fixture.captured().len();
        let resume = backend.resume_sandbox(target.clone()).await;
        let calls = fixture.captured();
        let targets = call_targets(&calls[before..]);
        if !matches!(resume, Err(Error::SandboxStateConflict { state }) if state == expected)
            || targets != machine_reads(read_history)
        {
            mismatches.push(format!(
                "{case}: expected {expected:?}, got {resume:?} and {targets:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
