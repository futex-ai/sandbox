//! Recover-only matching and cleanup of failed provider allocations.

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{Error, ProviderRef, SandboxLifecycle, SandboxLifetime, SandboxState};
use serde_json::{Value, json};

use super::{
    create_tests::{assert_adapter_error, idle_body},
    support::{
        API_KEY, BACKEND_ID, Fixture, INSTANCE_ID, INSTANCES, Reply, create_request, instance_for,
    },
};

#[tokio::test]
async fn ambiguous_create_replies_recover_without_a_second_post() {
    let failed = instance_for(INSTANCE_ID, &idle_body());
    for reply in [
        Reply::error(400, "invalid_request"),
        Reply::error(401, "invalid_api_key"),
        Reply::error(403, "ip_not_allowed"),
        Reply::json(
            402,
            json!([{"code": "insufficient_balance", "message": "/private-error-path"}]),
        ),
        Reply::error(409, "try_again"),
        Reply::error(502, "provisioning_failed"),
        Reply::error(503, "try_again"),
        Reply::error(500, "no_capacity"),
        Reply::json(503, json!({"error": "no_capacity"})),
        Reply::json(503, json!({"error": {"code": "no_capacity"}})),
        Reply::raw(201, API_KEY.as_bytes()),
    ] {
        let fixture = Fixture::start().await;
        fixture.server.reply(reply);
        let request = create_request(SandboxLifetime::IdleAutoPause);
        let error = fixture
            .backend
            .create_sandbox(request.clone())
            .await
            .unwrap_err();
        let diagnostics = format!("{error:?} {error}");
        assert!(!diagnostics.contains(API_KEY));
        assert!(!diagnostics.contains("/private-error-path"));
        assert!(
            matches!(error, Error::BackendUnavailable { backend_id } if backend_id == BACKEND_ID),
            "{diagnostics}"
        );
        let mut row = failed.clone();
        row["status"] = json!("failed");
        fixture
            .server
            .reply(Reply::json(200, json!({"data": [row]})));
        let recovered = fixture
            .backend
            .recover_sandbox_create(request)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(recovered.provider_ref.as_str(), INSTANCE_ID);
        assert_eq!(recovered.state, SandboxState::Failed);
        let calls = fixture.server.requests();
        let routes = calls
            .iter()
            .map(|request| (request.method.as_str(), request.path.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(routes, [("POST", INSTANCES), ("GET", INSTANCES)]);
    }
}

#[tokio::test]
async fn recovery_requires_one_exact_identity_in_the_complete_list() {
    let fixture = Fixture::start().await;
    let request = create_request(SandboxLifetime::IdleAutoPause);
    let row = instance_for(INSTANCE_ID, &idle_body());
    let mut unrelated = instance_for("box0000002", &idle_body());
    unrelated["metadata"] = Value::Null;

    fixture
        .server
        .reply(Reply::json(200, json!({"data": [unrelated]})));
    assert_eq!(
        fixture
            .backend
            .recover_sandbox_create(request.clone())
            .await
            .unwrap(),
        None
    );

    fixture
        .server
        .reply(Reply::json(200, json!({"data": [unrelated, row]})));
    let recovered = fixture
        .backend
        .recover_sandbox_create(request.clone())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.provider_ref.as_str(), INSTANCE_ID);
    assert_eq!(recovered.state, SandboxState::Ready);

    let second = instance_for("box0000002", &idle_body());
    fixture
        .server
        .reply(Reply::json(200, json!({"data": [row, second]})));
    let error = fixture
        .backend
        .recover_sandbox_create(request.clone())
        .await
        .unwrap_err();
    assert_adapter_error(&error, |error| {
        matches!(error, Agent37AdapterError::RecoveryConflict)
    });

    for field in [
        "sandbox_workspace",
        "sandbox_agent",
        "sandbox_consumer",
        "sandbox_lifetime",
        "sandbox_size",
        "sandbox_settings",
        "sandbox_network",
        "sandbox_snapshot",
        "sandbox_deployment",
        "sandbox_profile",
        "sandbox_sandbox",
        "sandbox_operation",
        "sandbox_correlation",
        "sandbox_unexpected",
    ] {
        let mut conflict = row.clone();
        conflict["metadata"][field] = json!("conflicting-value");
        fixture
            .server
            .reply(Reply::json(200, json!({"data": [conflict]})));
        let error = fixture
            .backend
            .recover_sandbox_create(request.clone())
            .await
            .unwrap_err();
        assert_adapter_error(&error, |error| {
            matches!(error, Agent37AdapterError::RecoveryConflict)
        });
    }
    assert!(
        fixture
            .server
            .requests()
            .iter()
            .all(|call| call.method == "GET" && call.path == INSTANCES)
    );
}

#[tokio::test]
async fn recovery_reports_network_mismatch_and_fails_incorrect_settings() {
    let fixture = Fixture::start().await;
    let request = create_request(SandboxLifetime::IdleAutoPause);
    let row = instance_for(INSTANCE_ID, &idle_body());
    for network in [json!("deny-all"), json!({"allow": ["example.invalid"]})] {
        let mut mismatch = row.clone();
        mismatch["network"] = network;
        fixture
            .server
            .reply(Reply::json(200, json!({"data": [mismatch]})));
        assert!(matches!(
            fixture
                .backend
                .recover_sandbox_create(request.clone())
                .await,
            Err(Error::SandboxNetworkPolicyMismatch)
        ));
    }
    for (field, value) in [
        ("template", json!("different-template")),
        ("type", json!("vm")),
        ("region", json!("eu")),
        ("mount_path", json!("/different-mount")),
        ("idle_timeout_seconds", json!(300)),
        ("public_ports", json!([{"port": 8080}])),
    ] {
        let mut mismatch = row.clone();
        mismatch[field] = value;
        fixture
            .server
            .reply(Reply::json(200, json!({"data": [mismatch]})));
        let recovered = fixture
            .backend
            .recover_sandbox_create(request.clone())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(recovered.provider_ref.as_str(), INSTANCE_ID, "{field}");
        assert_eq!(recovered.state, SandboxState::Failed, "{field}");
    }
}

#[tokio::test]
async fn resource_mismatch_requires_recovery_and_preserves_id_for_cleanup() {
    let fixture = Fixture::start().await;
    let request = create_request(SandboxLifetime::IdleAutoPause);
    let mut row = instance_for(INSTANCE_ID, &idle_body());
    row["resources"]["cpu"] = json!(1);
    fixture.server.reply(Reply::json(201, row.clone()));
    assert!(matches!(
        fixture.backend.create_sandbox(request.clone()).await,
        Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID
    ));
    fixture
        .server
        .reply(Reply::json(200, json!({"data": [row]})));
    let recovered = fixture
        .backend
        .recover_sandbox_create(request)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.provider_ref.as_str(), INSTANCE_ID);
    assert_eq!(recovered.state, SandboxState::Failed);
    fixture.server.reply(Reply::json(200, row));
    let inspected = fixture
        .backend
        .inspect_sandbox(ProviderRef::new(INSTANCE_ID))
        .await
        .unwrap();
    assert_eq!(inspected.state, SandboxState::Failed);
    fixture.server.reply(Reply::json(
        200,
        json!({"id": INSTANCE_ID, "deleted": true}),
    ));
    fixture
        .backend
        .destroy_sandbox(recovered.provider_ref)
        .await
        .unwrap();
    let calls = fixture.server.requests();
    let routes = calls
        .iter()
        .map(|request| (request.method.as_str(), request.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        routes,
        [
            ("POST", INSTANCES),
            ("GET", INSTANCES),
            ("GET", "/v1/instances/box0000001"),
            ("DELETE", "/v1/instances/box0000001")
        ]
    );
}

#[tokio::test]
async fn malformed_or_duplicate_list_rows_never_return_empty_recovery() {
    let fixture = Fixture::start().await;
    let request = create_request(SandboxLifetime::IdleAutoPause);
    let exact = instance_for(INSTANCE_ID, &idle_body());
    let mut unrelated = exact.clone();
    unrelated["metadata"] = Value::Null;
    for data in [
        json!([{"id": "../private-ref"}]),
        json!([exact, unrelated]),
        json!([exact, {"id": "box0000002", "status": "unknown"}]),
    ] {
        fixture
            .server
            .reply(Reply::json(200, json!({"data": data})));
        assert!(matches!(
            fixture.backend.recover_sandbox_create(request.clone()).await,
            Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID
        ));
    }
    let repeated = serde_json::to_string(&exact).unwrap().replace(
        r#""sandbox_consumer":"runtime""#,
        r#""sandbox_consumer":"browser","sandbox_consumer":"runtime""#,
    );
    fixture.server.reply(Reply::raw(
        200,
        format!(r#"{{"data":[{repeated}]}}"#).into_bytes(),
    ));
    assert!(matches!(
        fixture.backend.recover_sandbox_create(request).await,
        Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID
    ));
}
