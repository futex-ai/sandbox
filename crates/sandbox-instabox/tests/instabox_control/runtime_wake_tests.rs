//! One-shot wake state in inspection, recovery, and runtime access.

use std::time::Duration;

use sandbox_interface::{ProviderRef, SandboxLifecycle, SandboxLifetime, SandboxState};
use serde_json::{Value, json};

use super::{
    runtime_access_tests::{logged, logs, one_shot, refuses},
    support::{fixture::Fixture, requests::create_request, state::MACHINE_ID},
};

#[tokio::test]
async fn one_shot_resuming_is_creating_only_after_last_request_wake_and_previous_host_suspend() {
    for (trigger, expected) in [
        ("request", SandboxState::Creating),
        ("wake", SandboxState::Failed),
    ] {
        let fixture = Fixture::start().await;
        fixture.put_machine(one_shot("resuming"));
        logs(
            &fixture,
            MACHINE_ID,
            &[
                logged(MACHINE_ID, "suspend", "succeeded", Some("memory_pressure")),
                logged(MACHINE_ID, "resume", "running", Some(trigger)),
            ],
        );
        assert_eq!(
            fixture
                .backend()
                .inspect_sandbox(ProviderRef::new(MACHINE_ID))
                .await
                .unwrap()
                .state,
            expected
        );
        refuses(&fixture, expected).await;
    }
}

#[tokio::test]
async fn one_shot_recovery_reports_paused_during_a_wake_on_use_suspend() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let mut request = create_request();
    request.lifetime = SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(60),
    };
    let sandbox = backend.create_sandbox(request.clone()).await.unwrap();
    let id = sandbox.provider_ref.as_str();
    let mut machine = fixture.machine(id);
    machine["state"] = json!("suspending");
    machine["runtime"]["ready"] = json!(false);
    machine["autoSuspendAfterSeconds"] = Value::Null;
    machine["deleteAt"] = json!("2026-12-01T12:01:00Z");
    fixture.put_machine(machine);
    logs(
        &fixture,
        id,
        &[logged(id, "suspend", "succeeded", Some("memory_pressure"))],
    );
    assert_eq!(
        backend
            .recover_sandbox_create(request)
            .await
            .unwrap()
            .unwrap()
            .state,
        SandboxState::Paused
    );
}

#[tokio::test]
async fn one_shot_lifetime_metadata_must_be_valid_before_wake_evidence_can_allow_access() {
    let fixture = Fixture::start().await;
    let mut machine = one_shot("suspended");
    machine["metadata"]["sandbox.ttl"] = json!("invalid");
    fixture.put_machine(machine);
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
    refuses(&fixture, SandboxState::Failed).await;
}
