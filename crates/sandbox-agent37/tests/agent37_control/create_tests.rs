//! Exact create payloads, local validation, and definitive refusals.

use std::time::Duration;

use sandbox_agent37::{Agent37AdapterError, Agent37RuntimeConventions};
use sandbox_interface::{
    Error, ProviderRef, SandboxConsumer, SandboxLifecycle, SandboxLifetime, SandboxNetworkPolicy,
    SandboxState,
};
use serde_json::{Value, json};

use super::support::{
    API_KEY, BACKEND_ID, CREATED, Fixture, INSTANCE_ID, INSTANCES, Reply, config, create_request,
    instance_for,
};

#[tokio::test]
async fn creates_both_lifetimes_with_exact_body_and_no_preflight() {
    let idle = SandboxLifetime::IdleAutoPause;
    for (lifetime, idle_override) in [
        (idle, None),
        (idle, Some(1800)),
        (one_shot(60), None),
        (one_shot(86_400), None),
    ] {
        let mut request = create_request(lifetime);
        let mut expected = idle_body();
        let fixture = if let Some(seconds) = idle_override {
            let conventions = Agent37RuntimeConventions::default()
                .with_idle_timeout_seconds(seconds)
                .unwrap();
            expected["idle_timeout_seconds"] = json!(1800);
            expected["metadata"]["sandbox_settings"] =
                json!("v1:679401e185745925921b8e5e0abbe080b6c40065bc5cdd7f6d375592690e0b9a");
            Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await
        } else {
            Fixture::start().await
        };
        if let SandboxLifetime::OneShot { max_lifetime } = lifetime {
            request.consumer = SandboxConsumer::Browser;
            request.profile = "virtual-machine".to_owned();
            expected["template"] = json!("workspace-shell@2");
            expected["type"] = json!("vm");
            expected["region"] = json!("eu");
            expected["mount_path"] = json!("/private-mount");
            expected["resources"] = json!({"cpu": 4, "memory": 8, "disk": 90});
            expected["metadata"]["sandbox_profile"] = json!("virtual-machine");
            expected["metadata"]["sandbox_consumer"] = json!("browser");
            expected["metadata"]["sandbox_lifetime"] = json!("one_shot");
            expected["metadata"]["sandbox_one_shot_seconds"] =
                json!(max_lifetime.as_secs().to_string());
            expected["idle_timeout_seconds"] = if max_lifetime.as_secs() == 60 {
                json!(300)
            } else {
                json!(86_400)
            };
            expected["auto_delete_seconds"] = json!(3600);
            expected["metadata"]["sandbox_settings"] = if max_lifetime.as_secs() == 60 {
                json!("v1:35b68e8e1a1ef188e3854f4fc5f73ee111fb0fc92f148efaf0b1d15635da222c")
            } else {
                json!("v1:b5d1068d312de940be0e98689c3335f72d44eaca2c028d68fa57758e240f7a6f")
            };
        }
        let sandbox = fixture.backend.create_sandbox(request).await.unwrap();
        assert_eq!(sandbox.state, SandboxState::Ready);
        assert_eq!(sandbox.provider_ref.as_str(), INSTANCE_ID);
        let calls = fixture.server.requests();
        assert_eq!(calls.len(), 1, "one POST for {lifetime:?}");
        let call = &calls[0];
        assert_eq!((&*call.method, &*call.path), ("POST", INSTANCES));
        assert_eq!(call.headers["authorization"], format!("Bearer {API_KEY}"));
        assert_eq!(call.headers["content-type"], "application/json");
        assert_eq!(call.headers.get("x-agent37-key"), None);
        assert_eq!(call.headers.get("idempotency-key"), None);
        assert_eq!(
            call.body["idle_timeout_seconds"],
            expected["idle_timeout_seconds"]
        );
        assert_eq!(call.body, expected);
    }
}

#[tokio::test]
async fn rejects_network_snapshot_and_invalid_lifetimes_before_any_request() {
    let fixture = Fixture::start().await;
    for lifetime in [
        one_shot(0),
        one_shot(86_401),
        SandboxLifetime::OneShot {
            max_lifetime: Duration::from_millis(1500),
        },
    ] {
        let request = create_request(lifetime);
        let error = fixture
            .backend
            .create_sandbox(request.clone())
            .await
            .unwrap_err();
        let error_is_invalid_seconds = |error| {
            matches!(
                error,
                Error::InvalidSeconds {
                    field: "max_lifetime",
                    minimum: 1,
                    maximum: 86_400
                }
            )
        };
        assert!(error_is_invalid_seconds(unsent(error)));
        assert!(error_is_invalid_seconds(
            fixture
                .backend
                .recover_sandbox_create(request)
                .await
                .unwrap_err()
        ));
    }

    let mut request = create_request(SandboxLifetime::IdleAutoPause);
    request.network = SandboxNetworkPolicy::allowlist(vec![]).unwrap();
    let error = fixture
        .backend
        .create_sandbox(request.clone())
        .await
        .unwrap_err();
    assert!(
        matches!(unsent(error), Error::UnsupportedNetworkPolicy { policy } if policy == request.network)
    );
    let error = fixture
        .backend
        .recover_sandbox_create(request.clone())
        .await
        .unwrap_err();
    assert!(
        matches!(error, Error::UnsupportedNetworkPolicy { policy } if policy == request.network)
    );

    request.network = SandboxNetworkPolicy::Open;
    request.snapshot_provider_ref = Some(ProviderRef::new("/private-snapshot-ref"));
    let error = fixture
        .backend
        .create_sandbox(request.clone())
        .await
        .unwrap_err();
    assert_adapter_error(&unsent(error), |error| {
        matches!(error, Agent37AdapterError::InvalidSnapshotRef)
    });
    let error = fixture
        .backend
        .recover_sandbox_create(request)
        .await
        .unwrap_err();
    assert_adapter_error(&error, |error| {
        matches!(error, Agent37AdapterError::InvalidSnapshotRef)
    });
    assert!(!format!("{error:?} {error}").contains("/private-snapshot-ref"));
    assert_eq!(fixture.server.requests().len(), 0);
}

#[tokio::test]
async fn rejects_201_acknowledgments_that_do_not_confirm_requested_identity() {
    let fixture = Fixture::start().await;
    for (field, value) in [
        ("id", json!("../invalid")),
        ("status", json!("provisioning")),
        ("template", json!("workspace-other")),
        ("type", json!("vm")),
        ("region", json!("eu")),
        ("mount_path", json!("/different-mount")),
        ("auto_sleep", json!(false)),
        ("idle_timeout_seconds", json!(901)),
        ("auto_delete_seconds", json!(3600)),
        ("metadata", json!({})),
        ("network", json!("deny-all")),
        ("public_ports", json!([{"port": 8080}])),
    ] {
        let mut row = instance_for(INSTANCE_ID, &idle_body());
        row[field] = value;
        fixture.server.reply(Reply::json(201, row));
        let result = fixture
            .backend
            .create_sandbox(create_request(SandboxLifetime::IdleAutoPause))
            .await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID),
            "{field}"
        );
    }
    assert!(
        fixture
            .server
            .requests()
            .iter()
            .all(|call| call.method == "POST")
    );
}

pub(super) fn idle_body() -> Value {
    json!({
        "template": "workspace-shell",
        "resources": {"cpu": 2, "memory": 4, "disk": 4},
        "type": "default",
        "region": "us",
        "mount_path": "/workspace",
        "metadata": {
            "sandbox_deployment": "deployment-fixture",
            "sandbox_workspace": "0194d447-b1d0-7be5-aaf4-000000000003",
            "sandbox_agent": "0194d447-b1d0-7be5-aaf4-000000000004",
            "sandbox_consumer": "runtime",
            "sandbox_profile": "general",
            "sandbox_size": "profile",
            "sandbox_settings": "v1:12690f4251e19d6add25d21ca7822d0c29c52b2c703d828953ac530a2c77b10f",
            "sandbox_network": "open",
            "sandbox_snapshot": "none",
            "sandbox_sandbox": "0194d447-b1d0-7be5-aaf4-000000000001",
            "sandbox_operation": "0194d447-b1d0-7be5-aaf4-000000000002",
            "sandbox_correlation": "agent37-fixture:0194d447-b1d0-7be5-aaf4-000000000002",
            "sandbox_lifetime": "idle_auto_pause"
        },
        "env": {"AGENT37_MANAGED_TOKEN": "disabled", "AGENT37_STARTER_TOKEN": "disabled", "OPENCLAW_STARTER_TOKEN": "disabled"},
        "auto_sleep": true,
        "idle_timeout_seconds": 900,
        "auto_delete_seconds": null
    })
}

pub(super) fn one_shot(seconds: u64) -> SandboxLifetime {
    SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(seconds),
    }
}

pub(super) fn unsent(error: Error) -> Error {
    let Error::SandboxCreateNotSent { source } = error else {
        panic!("expected SandboxCreateNotSent, got {error:?}");
    };
    *source
}

pub(super) fn assert_adapter_error(error: &Error, matches: impl Fn(&Agent37AdapterError) -> bool) {
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(error) = source {
        if error
            .downcast_ref::<Agent37AdapterError>()
            .is_some_and(&matches)
        {
            return;
        }
        source = error.source();
    }
    panic!("expected a typed Agent37 cause, got {error:?}");
}
