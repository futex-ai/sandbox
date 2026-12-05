//! Recovery from a lost create reply across deployment changes.

use sandbox_agent37::{
    Agent37AdapterConfig, Agent37InstanceType, Agent37Profile, Agent37Region,
    Agent37RuntimeConventions, Agent37SandboxBackend, Agent37Shape,
};
use sandbox_interface::{
    BackendSandbox, ProviderRef, SandboxLifecycle, SandboxLifetime, SandboxState,
};
use serde_json::json;

use super::support::{
    API_KEY, BACKEND_ID, Fixture, INSTANCE_ID, INSTANCES, Reply,
    assertions::{assert_requests, assert_unavailable},
    create_request, instance_for,
};

#[tokio::test]
async fn recovers_after_lost_create_reply_when_deployment_changes() {
    let fixture = Fixture::start().await;
    let request = create_request(SandboxLifetime::IdleAutoPause);
    fixture.server.reply(Reply::disconnect());
    let error = fixture
        .backend
        .create_sandbox(request.clone())
        .await
        .unwrap_err();
    assert_unavailable(&error);
    assert_requests(&fixture, &[("POST", INSTANCES)]);
    let row = instance_for(INSTANCE_ID, &fixture.server.requests()[0].body);

    let expected = BackendSandbox {
        provider_ref: ProviderRef::new(INSTANCE_ID),
        state: SandboxState::Ready,
    };
    for profile_name in ["general", "replacement"] {
        let backend = recovery_backend(&fixture, profile_name);
        fixture
            .server
            .reply(Reply::json(200, json!({"data": [row]})));
        let result = backend.recover_sandbox_create(request.clone()).await;
        assert!(
            matches!(result, Ok(Some(ref recovered)) if recovered == &expected),
            "configured profile {profile_name}: {result:?}"
        );
    }
    assert_requests(
        &fixture,
        &[("POST", INSTANCES), ("GET", INSTANCES), ("GET", INSTANCES)],
    );
}

fn recovery_backend(fixture: &Fixture, profile_name: &str) -> Agent37SandboxBackend {
    let profile = Agent37Profile::new(
        "workspace-shell",
        Agent37InstanceType::Default,
        Agent37Region::Us,
        Agent37Shape::TwoByFour,
        6,
    )
    .unwrap();
    let conventions = Agent37RuntimeConventions::default()
        .with_idle_timeout_seconds(1800)
        .unwrap();
    let config = Agent37AdapterConfig::new(
        BACKEND_ID,
        API_KEY,
        [(profile_name.to_owned(), profile)].into(),
    )
    .unwrap()
    .with_runtime_conventions(conventions)
    .with_origins(&fixture.server.origin, &fixture.server.origin)
    .unwrap();
    Agent37SandboxBackend::with_trust_root(config, &fixture.server.root_pem).unwrap()
}
