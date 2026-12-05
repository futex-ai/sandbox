//! Network transport bounds and redirect refusal over loopback TLS.

use std::time::Duration;

use sandbox_agent37::Agent37SandboxBackend;
use sandbox_interface::{Error, SandboxLifecycle, SandboxLifetime};

use super::support::{
    API_KEY, BACKEND_ID, FakeServer, Fixture, INSTANCES, Reply, config, create_request,
};

#[tokio::test]
async fn credentialed_create_never_follows_a_redirect() {
    let source = FakeServer::start().await;
    let target = FakeServer::start().await;
    let roots = [source.root_pem.as_slice(), target.root_pem.as_slice()].concat();
    let config = config()
        .with_origins(&source.origin, &target.origin)
        .unwrap();
    let backend = Agent37SandboxBackend::with_trust_root(config, &roots).unwrap();
    source.reply(
        Reply::raw(307, Vec::new()).header("Location", format!("{}{INSTANCES}", target.origin)),
    );
    let result = backend
        .create_sandbox(create_request(SandboxLifetime::IdleAutoPause))
        .await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID)
    );
    assert_eq!(source.requests().len(), 1);
    assert_eq!(target.requests().len(), 0);
    assert!(!format!("{backend:?}").contains(API_KEY));
}

#[tokio::test]
async fn oversized_list_is_retryable_even_without_content_length() {
    let fixture = Fixture::start().await;
    let mut oversized = br#"{"data":[],"padding":""#.to_vec();
    oversized.extend(std::iter::repeat_n(b'a', 16 * 1024 * 1024));
    oversized.extend_from_slice(br#""}"#);
    fixture.server.reply(Reply::raw(200, oversized).chunked());
    let result = fixture
        .backend
        .recover_sandbox_create(create_request(SandboxLifetime::IdleAutoPause))
        .await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID)
    );
    assert_eq!(fixture.server.requests().len(), 1);
}

#[tokio::test]
async fn create_body_timeout_requires_recovery_instead_of_a_retry() {
    let fixture = Fixture::with_config(
        config().with_create_timeout_seconds(1).unwrap(),
        super::support::CREATED,
    )
    .await;
    fixture.server.reply(Reply::stall(201));
    let request = create_request(SandboxLifetime::IdleAutoPause);
    let result = tokio::time::timeout(
        Duration::from_secs(10),
        fixture.backend.create_sandbox(request.clone()),
    )
    .await;
    assert!(
        matches!(result, Ok(Err(Error::BackendUnavailable { backend_id })) if backend_id == BACKEND_ID)
    );
    assert_eq!(
        fixture
            .backend
            .recover_sandbox_create(request)
            .await
            .unwrap(),
        None
    );
    let calls = fixture.server.requests();
    let methods: Vec<_> = calls.iter().map(|call| call.method.as_str()).collect();
    assert_eq!(methods, ["POST", "GET"]);
}
