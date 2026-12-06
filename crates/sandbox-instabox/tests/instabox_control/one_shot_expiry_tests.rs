//! One-shot machines after the provider deletion deadline.

use sandbox_interface::{Error, ProviderRef, SandboxLifecycle, SandboxProcesses, SandboxState};
use serde_json::json;

use super::{
    runtime_access_tests::{logged, logs, one_shot},
    runtime_process_tests::request,
    support::{
        clock::fixed_at,
        fixture::Fixture,
        one_shot::ONE_SHOT_LIFETIME,
        requests::{CREATE_NAME_PATH, CREATED_ID, RECOVERY_LIST_PATH, create_request},
        resumable::{MACHINE_PATH, call_targets, observation},
        state::MACHINE_ID,
    },
};

#[tokio::test]
async fn inspection_reports_a_one_shot_as_destroying_from_its_deadline() {
    let fixture = Fixture::empty().await;
    let mut mismatches = Vec::new();
    for (state, now, expected) in [
        ("running", "2026-12-01T12:01:59.999Z", SandboxState::Ready),
        ("running", "2026-12-01T12:02:00Z", SandboxState::Destroying),
        ("deleted", "2026-12-01T12:02:00Z", SandboxState::Destroyed),
    ] {
        fixture.put_machine(observation(state, "one_shot"));
        let inspected = fixture
            .backend()
            .with_clock(fixed_at(now))
            .inspect_sandbox(ProviderRef::new(MACHINE_ID))
            .await;
        if !matches!(inspected, Ok(ref row) if row.state == expected) {
            mismatches.push(format!(
                "{state} at {now}: expected {expected:?}, got {inspected:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn runtime_access_refuses_an_expired_wake_on_use_one_shot_without_a_wake() {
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
    let result = fixture
        .backend()
        .with_clock(fixed_at("2026-12-01T12:01:00Z"))
        .stream_process(request())
        .await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Destroying
            })
        ),
        "{:?}",
        result.err()
    );
    assert_eq!(call_targets(&fixture.captured()), [("GET", MACHINE_PATH)]);
}

#[tokio::test]
async fn recovery_adopts_an_expired_one_shot_as_destroying() {
    let fixture = Fixture::empty().await;
    let backend = fixture
        .backend()
        .with_clock(fixed_at("2026-12-01T12:01:00Z"));
    let mut request = create_request();
    request.lifetime = ONE_SHOT_LIFETIME;
    backend.create_sandbox(request.clone()).await.unwrap();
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
        && row.state == SandboxState::Destroying),
        "{result:?}"
    );
    assert_eq!(
        call_targets(&fixture.captured()),
        [
            ("POST", "/v1/machines"),
            ("GET", RECOVERY_LIST_PATH),
            ("GET", CREATE_NAME_PATH),
        ]
    );
}
