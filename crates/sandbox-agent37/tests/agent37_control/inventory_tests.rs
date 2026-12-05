//! Provider identity, inventory metadata, and idempotent destruction.

use sandbox_agent37::{Agent37AdapterError, Agent37RuntimeConventions};
use sandbox_interface::{
    Error, ProviderRef, ResourceKind, SandboxConsumer, SandboxLifecycle, SandboxLifetime,
    SandboxState,
};
use serde_json::{Value, json};

use super::{
    create_tests::{assert_adapter_error, idle_body, one_shot},
    support::{
        API_KEY, BACKEND_ID, CREATED, Fixture, INSTANCE_ID, Reply, config, create_request,
        instance_for,
    },
};

#[tokio::test]
async fn managed_inventory_filters_deployment_and_preserves_known_metadata() {
    let conventions = Agent37RuntimeConventions::default()
        .with_metadata_key_prefix("fleet")
        .unwrap()
        .with_idle_timeout_seconds(1800)
        .unwrap();
    let fixture =
        Fixture::with_config(config().with_runtime_conventions(conventions), CREATED + 60).await;
    let mut request = create_request(one_shot(60));
    request.consumer = SandboxConsumer::Browser;
    fixture
        .backend
        .create_sandbox(request.clone())
        .await
        .unwrap();
    let mut known = instance_for(INSTANCE_ID, &fixture.server.requests()[0].body);
    known["status"] = json!("running");
    assert_eq!(known["metadata"]["fleet_consumer"], "browser");
    assert_eq!(known["metadata"]["sandbox_consumer"], Value::Null);
    let mut invalid = instance_for("box0000002", &idle_body());
    invalid["status"] = json!("sleeping");
    invalid["metadata"] = json!({
        "fleet_deployment": "deployment-fixture",
        "fleet_sandbox": "broken",
        "fleet_operation": {"invalid": "value"},
        "fleet_consumer": "unknown",
        "fleet_lifetime": "idle_auto_pause",
        "fleet_one_shot_seconds": 60
    });
    let mut malformed_ttl = instance_for("box0000003", &idle_body());
    malformed_ttl["metadata"] = json!({
        "fleet_deployment": "deployment-fixture",
        "fleet_lifetime": "one_shot",
        "fleet_one_shot_seconds": "86401"
    });
    let mut foreign = instance_for("box0000004", &idle_body());
    foreign["metadata"] = json!({"fleet_deployment": "foreign"});
    let mut unmarked = instance_for("box0000005", &idle_body());
    unmarked["metadata"] = Value::Null;
    fixture.server.reply(Reply::json(
        200,
        json!({"data": [known, invalid, malformed_ttl, foreign, unmarked]}),
    ));
    let rows = fixture
        .backend
        .list_managed_sandboxes("deployment-fixture".to_owned())
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].provider_ref.as_str(), INSTANCE_ID);
    assert_eq!(rows[0].sandbox_id, Some(request.sandbox_id));
    assert_eq!(rows[0].operation_id, Some(request.operation_id));
    assert_eq!(rows[0].consumer, Some(SandboxConsumer::Browser));
    assert_eq!(rows[0].lifetime, Some(request.lifetime));
    assert_eq!(rows[0].state, SandboxState::Destroying);
    assert_eq!(rows[1].sandbox_id, None);
    assert_eq!(rows[1].operation_id, None);
    assert_eq!(rows[1].consumer, None);
    assert_eq!(rows[1].lifetime, None);
    assert_eq!(rows[1].state, SandboxState::Paused);
    assert_eq!(rows[2].lifetime, None);
    let inspected = fixture
        .backend
        .inspect_sandbox(ProviderRef::new(INSTANCE_ID))
        .await
        .unwrap();
    assert_eq!(inspected.state, SandboxState::Destroying);
}

#[tokio::test]
async fn inspect_binds_identity_and_destroy_checks_target_confirmation() {
    let fixture = Fixture::start().await;
    let reference = ProviderRef::new(INSTANCE_ID);
    let invalid = ProviderRef::new("/private-error-path");
    let error = fixture
        .backend
        .inspect_sandbox(invalid.clone())
        .await
        .unwrap_err();
    assert_adapter_error(&error, |error| {
        matches!(error, Agent37AdapterError::InvalidInstanceId)
    });
    assert!(!format!("{error:?} {error}").contains("/private-error-path"));
    let error = fixture.backend.destroy_sandbox(invalid).await.unwrap_err();
    assert_adapter_error(&error, |error| {
        matches!(error, Agent37AdapterError::InvalidInstanceId)
    });
    assert_eq!(fixture.server.requests().len(), 0);

    let sandbox = fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::IdleAutoPause))
        .await
        .unwrap();
    assert_eq!(sandbox.provider_ref, reference);
    fixture
        .server
        .reply(Reply::json(200, instance_for("box0000002", &idle_body())));
    assert!(matches!(
        fixture.backend.inspect_sandbox(reference.clone()).await,
        Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID
    ));
    fixture.server.reply(Reply::error(403, "ip_not_allowed"));
    let error = fixture
        .backend
        .inspect_sandbox(reference.clone())
        .await
        .unwrap_err();
    assert_adapter_error(&error, |error| {
        matches!(error, Agent37AdapterError::Unauthorized)
    });
    assert!(!format!("{error:?} {error}").contains(API_KEY));
    assert!(!format!("{error:?} {error}").contains("/private-error-path"));

    let mut results = Vec::new();
    for (case, reply) in [
        (
            "different ID",
            Reply::json(200, json!({"id": "box0000002", "deleted": true})),
        ),
        (
            "deletion not confirmed",
            Reply::json(200, json!({"id": INSTANCE_ID, "deleted": false})),
        ),
        (
            "template identity instead of an instance ID",
            Reply::json(200, json!({"name": INSTANCE_ID, "deleted": true})),
        ),
        (
            "positional deletion reply",
            Reply::json(200, json!([INSTANCE_ID, null, true])),
        ),
        ("non-completion status", Reply::error(202, "try_again")),
    ] {
        fixture.server.reply(reply);
        results.push((
            case,
            fixture.backend.destroy_sandbox(reference.clone()).await,
        ));
    }
    assert!(
        results.iter().all(|(_, result)| matches!(
            result,
            Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID
        )),
        "{results:?}"
    );
    fixture
        .backend
        .destroy_sandbox(reference.clone())
        .await
        .unwrap();
    fixture
        .backend
        .destroy_sandbox(reference.clone())
        .await
        .unwrap();
    assert_eq!(fixture.server.remaining_instances(), 0);
    assert!(matches!(
        fixture.backend.inspect_sandbox(reference).await,
        Err(Error::NotFound {
            resource: ResourceKind::Sandbox
        })
    ));
    let calls = fixture.server.requests();
    assert!(
        calls[1..]
            .iter()
            .all(|call| call.path == "/v1/instances/box0000001")
    );
}
