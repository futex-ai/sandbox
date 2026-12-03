//! One-shot lifetime evidence across inspection and managed inventory.

use sandbox_interface::{ProviderRef, SandboxLifecycle, SandboxState};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    one_shot::{ONE_SHOT_LIFETIME, conflicting_evidence, report_lifetime},
    requests::CREATED_ID,
    state::machine,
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
