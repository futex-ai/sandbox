//! Snapshot restore keeps the requested profile, pin, and recovery identity.

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, SandboxConsumer, SandboxLifecycle,
    SandboxSizeSelection, SandboxState,
};
use serde_json::json;

use super::{
    create_tests::{assert_adapter_error, idle_body, one_shot, unsent},
    snapshot_fixture::{OTHER_PIN, PINNED},
    support::{
        Fixture, INSTANCE_ID, INSTANCES, Reply,
        assertions::{assert_requests, assert_unavailable},
        create_request,
    },
};

#[tokio::test]
async fn restore_sends_the_pinned_template_and_recovers_only_the_recorded_selection() {
    let mut request = create_request(one_shot(600));
    request.profile = "virtual-machine".to_owned();
    request.size = Some(SandboxSizeSelection::ProviderSize("4x16".to_owned()));
    request.snapshot_provider_ref = Some(ProviderRef::new(PINNED));

    let fixture = Fixture::start().await;
    let expected = BackendSandbox {
        provider_ref: ProviderRef::new(INSTANCE_ID),
        state: SandboxState::Ready,
    };
    assert_eq!(
        fixture
            .backend
            .create_sandbox(request.clone())
            .await
            .unwrap(),
        expected
    );
    let mut body = idle_body();
    body["template"] = json!(PINNED);
    body["type"] = json!("vm");
    body["region"] = json!("eu");
    body["mount_path"] = json!("/private-mount");
    body["resources"] = json!({"cpu": 4, "memory": 16, "disk": 90});
    body["idle_timeout_seconds"] = json!(600);
    body["auto_delete_seconds"] = json!(3600);
    body["metadata"]["sandbox_snapshot"] = json!(PINNED);
    body["metadata"]["sandbox_profile"] = json!("virtual-machine");
    body["metadata"]["sandbox_size"] = json!("provider:4x16");
    body["metadata"]["sandbox_lifetime"] = json!("one_shot");
    body["metadata"]["sandbox_one_shot_seconds"] = json!("600");
    body["metadata"]["sandbox_settings"] =
        json!("v1:5ff7f373ad79d18cab54260d165f26592d7be18a08b926c4d64e1d1f8ea07c07");
    assert_eq!(fixture.server.requests()[0].body, body);
    assert_eq!(
        fixture
            .backend
            .recover_sandbox_create(request.clone())
            .await
            .unwrap(),
        Some(expected)
    );

    let mut other = request.clone();
    other.snapshot_provider_ref = Some(ProviderRef::new(OTHER_PIN));
    let error = fixture
        .backend
        .recover_sandbox_create(other)
        .await
        .unwrap_err();
    assert_adapter_error(&error, |error| {
        matches!(error, Agent37AdapterError::RecoveryConflict)
    });
    assert_requests(
        &fixture,
        &[("POST", INSTANCES), ("GET", INSTANCES), ("GET", INSTANCES)],
    );

    let fixture = Fixture::start().await;
    let mut browser = request.clone();
    browser.consumer = SandboxConsumer::Browser;
    let error = fixture.backend.create_sandbox(browser).await.unwrap_err();
    let cause = unsent(error);
    assert!(
        matches!(
            cause,
            Error::RuntimeConsumerRequired {
                resource: ResourceKind::Snapshot,
                consumer: SandboxConsumer::Browser
            }
        ),
        "{cause:?}"
    );
    assert_requests(&fixture, &[]);

    for (status, code) in [(400, "invalid_request"), (409, "try_again")] {
        fixture.server.reply(Reply::error(status, code));
        let error = fixture
            .backend
            .create_sandbox(request.clone())
            .await
            .unwrap_err();
        assert_unavailable(&error);
        assert_eq!(
            fixture
                .backend
                .recover_sandbox_create(request.clone())
                .await
                .unwrap(),
            None
        );
    }
    assert_requests(
        &fixture,
        &[("POST", INSTANCES), ("GET", INSTANCES)].repeat(2),
    );
}
