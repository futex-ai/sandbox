//! Exact inspection and deployment-scoped, bounded inventory.

use std::time::Duration;

use sandbox_instabox::{
    InstaboxAdapterError,
    control::{api::InstaboxControlApi, machine::MachineMetadata},
};
use sandbox_interface::{
    BackendManagedSandbox, Error, ProviderRef, ResourceKind, SandboxConsumer, SandboxLifecycle,
    SandboxLifetime, SandboxState,
};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    one_shot::report_lifetime,
    requests::{CREATED_ID, OTHER_ID},
    state::machine,
    wire::Reply,
};

const LIST: &str = "/v1/machines?limit=100&metadata=sandbox.deployment%3Afixture-deployment";
const INSPECT_PATH: &str = "/v1/machines/m_aaaaaaaaaaaaaaaaaaaaaaaaab";

#[tokio::test]
async fn inspection_maps_every_state_for_both_lifetimes() {
    use SandboxState::{Creating, Destroyed, Destroying, Failed, Paused, Ready};

    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let idle_machine = machine(
        CREATED_ID,
        "test-machine",
        json!({"sandbox.lifetime": "idle_auto_pause"}),
    );
    let mut one_shot_machine = machine(
        CREATED_ID,
        "test-machine",
        json!({"sandbox.lifetime": "one_shot", "sandbox.ttl": "60"}),
    );
    report_lifetime(&mut one_shot_machine);
    let mut missing_deadline = one_shot_machine.clone();
    missing_deadline.as_object_mut().unwrap().remove("deleteAt");
    let mut mismatches = Vec::new();
    for (state, toward, ready, idle, one_shot) in [
        ("creating", None, false, Creating, Creating),
        ("starting", None, false, Creating, Creating),
        ("running", None, false, Creating, Creating),
        ("running", None, true, Ready, Ready),
        ("stopping", None, false, Failed, Failed),
        ("stopping", Some("running"), false, Creating, Creating),
        ("stopped", None, false, Failed, Failed),
        ("stopped", Some("running"), false, Creating, Creating),
        ("stopped", Some("stopped"), false, Failed, Failed),
        ("suspending", None, false, Paused, Failed),
        ("suspended", None, false, Paused, Failed),
        ("suspended", Some("running"), false, Paused, Failed),
        ("resuming", None, false, Creating, Failed),
        ("deleting", None, false, Destroying, Destroying),
        ("deleted", None, false, Destroyed, Destroyed),
        ("error", None, false, Failed, Failed),
    ] {
        for (case, mut row, expected) in [
            ("idle auto-pause", idle_machine.clone(), idle),
            (
                "one-shot with lifetime evidence",
                one_shot_machine.clone(),
                one_shot,
            ),
            (
                "one-shot without deadline",
                missing_deadline.clone(),
                Failed,
            ),
        ] {
            row["state"] = json!(state);
            row["runtime"]["ready"] = json!(ready);
            if let Some(desired) = toward {
                row["desiredState"] = json!(desired);
                row["operationId"] = json!("op_fixture-active");
            }
            fixture.put_machine(row);
            let result = backend.inspect_sandbox(ProviderRef::new(CREATED_ID)).await;
            if !matches!(result, Ok(ref sandbox) if sandbox.state == expected && sandbox.provider_ref.as_str() == CREATED_ID)
            {
                mismatches.push(format!(
                    "{case}, {state}, operation toward {toward:?}, ready={ready}: expected {expected:?}, got {result:?}"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn inspection_fences_wrong_ids_and_maps_missing_sandboxes() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let result = backend.inspect_sandbox(ProviderRef::new(CREATED_ID)).await;
    assert!(
        matches!(
            result,
            Err(Error::NotFound {
                resource: ResourceKind::Sandbox
            })
        ),
        "{result:?}"
    );
    fixture.reply_once(
        "GET",
        INSPECT_PATH,
        Reply::json(200, machine(OTHER_ID, "different-machine", json!({}))),
    );
    let result = backend.inspect_sandbox(ProviderRef::new(CREATED_ID)).await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{result:?}"
    );
}

#[tokio::test]
async fn managed_inventory_reads_pages_and_keeps_only_valid_deployment_metadata() {
    let fixture = Fixture::empty().await;
    fixture.set_page_size(1);
    let mut known = machine(
        CREATED_ID,
        "known-machine",
        json!({
            "sandbox.deployment": "fixture-deployment",
            "sandbox.operation": "019b0000-0000-7000-8000-000000000004",
            "sandbox.id": "019b0000-0000-7000-8000-000000000003",
            "sandbox.consumer": "browser",
            "sandbox.lifetime": "one_shot",
            "sandbox.ttl": "60",
        }),
    );
    report_lifetime(&mut known);
    fixture.put_machine(known);
    let mut malformed = machine(
        OTHER_ID,
        "unknown-machine",
        json!({
            "sandbox.deployment": "fixture-deployment",
            "sandbox.operation": "bad-operation",
            "sandbox.id": "bad-sandbox",
            "sandbox.consumer": "unknown",
            "sandbox.lifetime": "one_shot",
            "sandbox.ttl": "59",
        }),
    );
    malformed["state"] = json!("suspended");
    fixture.put_machine(malformed.clone());
    let foreign = machine(
        "m_aaaaaaaaaaaaaaaaaaaaaaaaad",
        "foreign-machine",
        json!({"sandbox.deployment": "other-deployment"}),
    );
    fixture.put_machine(foreign.clone());

    let backend = fixture.backend();
    let result = backend
        .list_managed_sandboxes("fixture-deployment".to_owned())
        .await;
    assert_eq!(
        result.unwrap(),
        [
            BackendManagedSandbox {
                provider_ref: ProviderRef::new(CREATED_ID),
                state: SandboxState::Ready,
                sandbox_id: Some("019b0000-0000-7000-8000-000000000003".parse().unwrap()),
                operation_id: Some("019b0000-0000-7000-8000-000000000004".parse().unwrap()),
                consumer: Some(SandboxConsumer::Browser),
                lifetime: Some(SandboxLifetime::OneShot {
                    max_lifetime: Duration::from_secs(60)
                }),
            },
            BackendManagedSandbox {
                provider_ref: ProviderRef::new(OTHER_ID),
                state: SandboxState::Failed,
                sandbox_id: None,
                operation_id: None,
                consumer: None,
                lifetime: None,
            },
        ]
    );
    let requests = fixture.captured();
    assert_eq!(
        requests
            .iter()
            .map(|row| row.path.as_str())
            .collect::<Vec<_>>(),
        [
            LIST,
            "/v1/machines?limit=100&metadata=sandbox.deployment%3Afixture-deployment&cursor=1"
        ]
    );

    fixture.reply_once(
        "GET",
        LIST,
        Reply::json(
            200,
            json!({"machines": [foreign, malformed], "nextCursor": null}),
        ),
    );
    let result = backend
        .list_managed_sandboxes("fixture-deployment".to_owned())
        .await;
    assert!(
        matches!(result, Ok(ref rows) if rows.len() == 1 && rows[0].provider_ref.as_str() == OTHER_ID),
        "{result:?}"
    );
}

#[tokio::test]
async fn inventory_refuses_repeated_cursors_and_machine_ids() {
    for repeated_id in [false, true] {
        let fixture = Fixture::empty().await;
        let first = machine(CREATED_ID, "first", json!({}));
        let second = machine(OTHER_ID, "second", json!({}));
        let repeated = if repeated_id { first.clone() } else { second };
        fixture.reply_once(
            "GET",
            "/v1/machines?limit=100",
            Reply::json(
                200,
                json!({
                    "machines": [first], "nextCursor": "1"
                }),
            ),
        );
        fixture.reply_once("GET", "/v1/machines?limit=100&cursor=1", Reply::json(200, json!({
            "machines": [repeated], "nextCursor": if repeated_id { json!(null) } else { json!("1") }
        })));
        let result = fixture
            .control(Default::default())
            .list_machines(MachineMetadata::new())
            .await;
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidPagination)),
            "{result:?}"
        );
        assert_eq!(fixture.captured().len(), 2);
    }
}

#[tokio::test]
async fn inventory_requires_an_explicit_next_cursor_or_null() {
    let fixture = Fixture::empty().await;
    fixture.reply_once(
        "GET",
        "/v1/machines?limit=100",
        Reply::json(200, json!({"machines": []})),
    );
    let result = fixture
        .control(Default::default())
        .list_machines(MachineMetadata::new())
        .await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::InvalidResponse)),
        "{result:?}"
    );
}
