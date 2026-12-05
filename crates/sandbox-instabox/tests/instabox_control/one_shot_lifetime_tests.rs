//! One-shot lifetime evidence across inspection and managed inventory.

use sandbox_interface::{
    Error, ProviderRef, SandboxLifecycle, SandboxResumableLifecycle, SandboxState,
};
use serde_json::json;

use super::{
    runtime_access_tests::{LOGS_PATH, logged, logs},
    support::{
        fixture::Fixture,
        one_shot::{ONE_SHOT_LIFETIME, conflicting_evidence, report_lifetime},
        requests::CREATED_ID,
        resumable::{call_targets, observation},
        state::{MACHINE_ID, machine},
    },
};

#[tokio::test]
async fn inspection_and_managed_inventory_require_one_shot_lifetime_evidence() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let target = ProviderRef::new(CREATED_ID);
    let mut valid = machine(
        CREATED_ID,
        "one-shot-machine",
        json!({
            "sandbox.deployment": "fixture-deployment",
            "sandbox.lifetime": "one_shot",
            "sandbox.ttl": "60",
        }),
    );
    report_lifetime(&mut valid);
    let observations =
        std::iter::once(("deadline at allowance", valid.clone(), SandboxState::Ready)).chain(
            conflicting_evidence(&valid).map(|(case, row)| (case, row, SandboxState::Failed)),
        );
    let mut mismatches = Vec::new();
    for (case, mut row, running_state) in observations {
        for (state, expected) in [
            ("running", running_state),
            ("suspended", SandboxState::Failed),
        ] {
            row["state"] = json!(state);
            row["runtime"]["ready"] = json!(state == "running");
            fixture.put_machine(row.clone());
            let inspected = backend.inspect_sandbox(target.clone()).await;
            if !matches!(inspected, Ok(ref sandbox) if sandbox.provider_ref == target && sandbox.state == expected)
            {
                mismatches.push(format!(
                    "{case}, {state}, inspection expected {expected:?}: {inspected:?}"
                ));
            }
            let inventory = backend
                .list_managed_sandboxes("fixture-deployment".to_owned())
                .await;
            if !matches!(inventory.as_deref(), Ok([row]) if row.provider_ref == target
                && row.state == expected && row.lifetime == Some(ONE_SHOT_LIFETIME))
            {
                mismatches.push(format!(
                    "{case}, {state}, inventory expected {expected:?}: {inventory:?}"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn incomplete_one_shot_labels_fail_inspection_inventory_and_resume() {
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
    for (case, ttl) in [
        ("missing maximum", None),
        ("maximum below range", Some("59")),
        ("non-numeric maximum", Some("invalid")),
    ] {
        for state in ["running", "suspended"] {
            let mut row = observation(state, "one_shot");
            let labels = row["metadata"].as_object_mut().unwrap();
            labels.insert("sandbox.deployment".to_owned(), json!("fixture-deployment"));
            match ttl {
                Some(ttl) => {
                    labels.insert("sandbox.ttl".to_owned(), json!(ttl));
                }
                None => {
                    labels.remove("sandbox.ttl");
                }
            }
            row.as_object_mut().unwrap().remove("deleteAt");
            fixture.put_machine(row);
            let before = fixture.captured().len();

            let inspection = backend.inspect_sandbox(target.clone()).await;
            if !matches!(inspection, Ok(ref row) if row.provider_ref == target
                && row.state == SandboxState::Failed)
            {
                mismatches.push(format!(
                    "{case}, {state}: inspection expected Failed, got {inspection:?}"
                ));
            }
            let inventory = backend
                .list_managed_sandboxes("fixture-deployment".to_owned())
                .await;
            if !matches!(inventory.as_deref(), Ok([row]) if row.provider_ref == target
                && row.state == SandboxState::Failed && row.lifetime.is_none())
            {
                mismatches.push(format!(
                    "{case}, {state}: inventory expected Failed with lifetime None, got {inventory:?}"
                ));
            }
            let resume = backend.resume_sandbox(target.clone()).await;
            if !matches!(
                resume,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed
                })
            ) {
                mismatches.push(format!(
                    "{case}, {state}: resume expected Failed conflict, got {resume:?}"
                ));
            }
            let calls = fixture.captured();
            let unexpected_calls: Vec<_> = call_targets(&calls[before..])
                .into_iter()
                .filter(|&(method, path)| method != "GET" || path == LOGS_PATH)
                .collect();
            assert_eq!(
                unexpected_calls,
                [],
                "{case}, {state}: mutation or logs read"
            );
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
