//! Exact template and snapshot create payloads and acknowledgments.

use std::time::Duration;

use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, SandboxLifecycle, SandboxLifetime, SandboxSizeSelection,
    SandboxState,
};
use serde_json::{Value, json};

use super::support::{
    fixture::Fixture,
    requests::{CREATED_ID, OPERATION_KEY, create_request},
    snapshots::snapshot,
    state::{MACHINE_ID, SNAPSHOT_ID, operation, provider_error},
    wire::Reply,
};

#[tokio::test]
async fn idle_template_create_sends_one_post_with_exact_body_and_key() {
    let fixture = Fixture::empty().await;
    let result = fixture.backend().create_sandbox(create_request()).await;
    let requests = fixture.captured();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/v1/machines");
    assert_eq!(
        requests[0].headers["idempotency-key"],
        "019b0000-0000-7000-8000-000000000004"
    );
    assert_eq!(requests[0].headers["content-type"], "application/json");
    assert_eq!(requests[0].body, idle_body());
    assert_created(result);
}

#[tokio::test]
async fn one_shot_template_create_sends_deadline_and_disables_suspend() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let mut request = create_request();
    request.lifetime = SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(86_400),
    };
    let result = backend.create_sandbox(request).await;
    let requests = fixture.captured();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].headers["idempotency-key"], OPERATION_KEY);
    let mut expected = idle_body();
    expected["autoSuspendAfterSeconds"] = json!(0);
    expected["maxRunMinutes"] = json!(-1);
    expected["deleteAfterSeconds"] = json!(86_400);
    expected["metadata"]["sandbox.lifetime"] = json!("one_shot");
    expected["metadata"]["sandbox.ttl"] = json!("86400");
    assert_eq!(requests[0].body, expected);
    assert_created(result);
    let observed = backend.inspect_sandbox(ProviderRef::new(CREATED_ID)).await;
    assert!(
        matches!(observed, Ok(ref sandbox) if sandbox.provider_ref.as_str() == CREATED_ID && sandbox.state == SandboxState::Ready),
        "{observed:?}"
    );
}

#[tokio::test]
async fn provider_size_overrides_profile_and_records_the_selection() {
    let fixture = Fixture::empty().await;
    let mut request = create_request();
    request.size = Some(SandboxSizeSelection::ProviderSize(
        "8vcpu-16384mib".to_owned(),
    ));
    let result = fixture.backend().create_sandbox(request).await;
    let requests = fixture.captured();
    assert_eq!(requests.len(), 1);
    let mut expected = idle_body();
    expected["vcpus"] = json!(8);
    expected["memMiB"] = json!(16384);
    expected["metadata"]["sandbox.requested-size"] = json!("provider:8vcpu-16384mib");
    expected["metadata"]["sandbox.size"] = json!("8vcpu-16384mib");
    assert_eq!(requests[0].body, expected);
    assert_created(result);
}

#[tokio::test]
async fn snapshot_source_sends_only_snapshot_and_any_explicit_size() {
    let fixture = Fixture::empty().await;
    fixture.put_snapshot(snapshot(SNAPSHOT_ID, "saved-template", MACHINE_ID, "ready"));
    let backend = fixture.backend();
    let mut request = create_request();
    request.snapshot_provider_ref = Some(ProviderRef::new(SNAPSHOT_ID));
    let implicit = backend.create_sandbox(request.clone()).await;
    request.operation_id = "019b0000-0000-7000-8000-000000000005".parse().unwrap();
    request.size = Some(SandboxSizeSelection::ProviderSize(
        "2vcpu-4096mib".to_owned(),
    ));
    let explicit = backend.create_sandbox(request).await;
    let requests = fixture.captured();
    assert_eq!(requests.len(), 2);
    let mut expected = idle_body();
    let body = expected.as_object_mut().unwrap();
    for key in ["templateId", "vcpus", "memMiB"] {
        body.remove(key);
    }
    expected["snapshotId"] = json!("sn_abcdefghijklmnopqrstuvwxyz");
    expected["metadata"]["sandbox.from"] = json!("snapshot:sn_abcdefghijklmnopqrstuvwxyz");
    expected["metadata"]["sandbox.size"] = json!("snapshot");
    assert_eq!(requests[0].body, expected);
    expected["name"] = json!("sandbox-019b0000-0000-7000-8000-000000000005");
    expected["metadata"]["sandbox.operation"] = json!("019b0000-0000-7000-8000-000000000005");
    expected["metadata"]["sandbox.requested-size"] = json!("provider:2vcpu-4096mib");
    expected["metadata"]["sandbox.size"] = json!("2vcpu-4096mib");
    expected["vcpus"] = json!(2);
    expected["memMiB"] = json!(4096);
    assert_eq!(requests[1].body, expected);
    assert_created(implicit);
    assert!(
        matches!(explicit, Ok(ref sandbox) if sandbox.state == SandboxState::Creating),
        "{explicit:?}"
    );
}

#[tokio::test]
async fn accepted_create_operation_always_reports_creating() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    for state in ["queued", "running", "succeeded"] {
        fixture.reply_once(
            "POST",
            "/v1/machines",
            Reply::json(202, operation("op_create", CREATED_ID, "create", state)),
        );
        assert_created(backend.create_sandbox(create_request()).await);
    }
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|row| (row.method.as_str(), row.path.as_str()))
            .collect::<Vec<_>>(),
        [("POST", "/v1/machines"); 3]
    );
}

#[tokio::test]
async fn create_without_valid_acceptance_stays_uncertain() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let mut failed_spec = operation("op_create", CREATED_ID, "create", "failed");
    failed_spec["error"] = json!({
        "code": "spec_not_allowed", "message": "fixture spec refusal",
        "requestId": "fixture", "retryable": false, "operationId": null,
    });
    for reply in [
        Reply::json(
            200,
            operation("op_create", CREATED_ID, "create", "succeeded"),
        ),
        Reply::json(
            202,
            operation("op_delete", CREATED_ID, "delete", "succeeded"),
        ),
        Reply::json(202, operation("op_create", CREATED_ID, "create", "failed")),
        Reply::json(
            202,
            operation("op_create", "../invalid", "create", "queued"),
        ),
        Reply::json(202, json!({"id": "op_create"})),
        Reply::json(202, failed_spec),
        Reply::json(403, json!({"code": "spec_not_allowed"})),
        provider_error(429, "spec_not_allowed", false, None, None),
    ] {
        fixture.reply_once("POST", "/v1/machines", reply);
        let result = backend.create_sandbox(create_request()).await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{result:?}"
        );
    }
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|row| (row.method.as_str(), row.path.as_str()))
            .collect::<Vec<_>>(),
        [("POST", "/v1/machines"); 8]
    );
}

fn idle_body() -> Value {
    json!({
        "name": "sandbox-019b0000-0000-7000-8000-000000000004",
        "templateId": "fixture-template",
        "vcpus": 4,
        "memMiB": 8192,
        "failFast": true,
        "autoSuspendAfterSeconds": 1800,
        "vault": false,
        "secrets": [],
        "metadata": {
            "sandbox.version": "1",
            "sandbox.backend": "fixture-backend",
            "sandbox.deployment": "fixture-deployment",
            "sandbox.operation": "019b0000-0000-7000-8000-000000000004",
            "sandbox.id": "019b0000-0000-7000-8000-000000000003",
            "sandbox.workspace": "019b0000-0000-7000-8000-000000000001",
            "sandbox.agent": "019b0000-0000-7000-8000-000000000002",
            "sandbox.consumer": "runtime",
            "sandbox.profile": "general",
            "sandbox.requested-size": "profile",
            "sandbox.size": "4vcpu-8192mib",
            "sandbox.network": "open",
            "sandbox.lifetime": "idle_auto_pause",
            "sandbox.from": "none",
        },
    })
}

fn assert_created(result: sandbox_interface::Result<BackendSandbox>) {
    assert!(
        matches!(result, Ok(ref sandbox)
        if sandbox.provider_ref.as_str() == "m_aaaaaaaaaaaaaaaaaaaaaaaaab"
            && sandbox.state == SandboxState::Creating),
        "{result:?}"
    );
}
