//! Port ingress conformance and guard results over local TLS.

use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{
    BackendPortIngressRequest, Error, PortIngress, ProviderRef, Result, SandboxLifetime,
    SandboxPortIngress, exercise_port_ingress,
};
use serde_json::json;

use super::support::{
    API_KEY, Action, BACKEND_ID, CREATED, Fault, Fixture, INSTANCE_ID, INSTANCES, Reply,
    SIGNED_TOKEN, config,
};

/// Port used by the shared ingress probe.
pub(super) const PORT: u16 = 4173;

#[tokio::test]
async fn ingress_probe_checks_the_port_before_mint_and_cleans_up() {
    let fixture = Fixture::start().await;
    exercise_port_ingress(
        &fixture.backend,
        &fixture.backend,
        "general",
        SandboxLifetime::IdleAutoPause,
    )
    .await
    .unwrap();

    let requests = fixture.server.requests();
    let routes: Vec<_> = requests
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect();
    assert_eq!(
        routes,
        [
            ("POST", INSTANCES),
            ("GET", INSTANCES),
            ("GET", "/v1/instances/box0000001"),
            ("POST", "/v1/instances/box0000001/exec"),
            ("POST", "/v1/instances/box0000001/signed-url"),
            ("DELETE", "/v1/instances/box0000001"),
        ]
    );
    assert_eq!(fixture.server.runtime_actions(), [Action::PortGuard]);
    assert_eq!(
        fixture.server.port_guard_arguments(),
        [[
            "node",
            "sandbox-workload",
            "/var/lib/sandbox-runtime",
            "4173"
        ]]
    );
    assert_eq!(
        requests[4].body,
        json!({"port":4173, "ttl_seconds":3600, "embed":true})
    );
    assert_eq!(fixture.server.remaining_instances(), 0);
}

#[tokio::test]
async fn ingress_uses_configured_routing_and_ttl_with_redacted_upstream() {
    let conventions = Agent37RuntimeConventions::default()
        .with_routing_domain("preview.example.test")
        .unwrap()
        .with_ingress_link_lifetime_seconds(987)
        .unwrap()
        .with_accounts("fixture-controller", "fixture-workload")
        .unwrap();
    let fixture =
        Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await;
    let reference = fixture.running().await;
    let upstream =
        "https://box0000001-5173-0123456789abcdef0123456789abcdef01234567.preview.example.test/";
    fixture.server.signed_url_reply(Reply::json(
        201,
        json!({
            "url": "https://box0000001-5173-0123456789abcdef0123456789abcdef01234567.agent37.app/",
            "port": 5173,
            "expires_at": CREATED + 987,
            "domain_urls": [
                "https://box0000001-5173-0123456789abcdef0123456789abcdef01234567.ignored.example.test/",
                upstream
            ],
            "extra": true
        }),
    ));
    let result = resolve(&fixture, &reference, 5173).await.unwrap();
    assert_eq!(result.upstream_url(), upstream);
    assert_eq!(result.credential(), None);
    let diagnostic = format!("{result:?}");
    for secret in [upstream, SIGNED_TOKEN, API_KEY] {
        assert!(!diagnostic.contains(secret));
    }
    assert!(diagnostic.contains("[redacted]"));
    assert_eq!(
        fixture.server.port_guard_arguments(),
        [[
            "fixture-controller",
            "fixture-workload",
            "/var/lib/sandbox-runtime",
            "5173"
        ]]
    );
    let requests = fixture.server.requests();
    assert_eq!(
        requests.last().unwrap().body,
        json!({"port":5173, "ttl_seconds":987, "embed":true})
    );
}

#[tokio::test]
async fn ingress_rejects_reserved_ports_before_any_request() {
    let fixture = Fixture::start().await;
    let reference = ProviderRef::new(INSTANCE_ID);
    for port in [0, 22022, 7681] {
        let result = resolve(&fixture, &reference, port).await;
        assert!(
            matches!(result, Err(Error::InvalidPort)),
            "port {port}: {result:?}"
        );
    }
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test]
async fn ingress_refuses_foreign_ports_and_invalid_guard_replies_without_minting() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (code, stdout, stderr, invalid_port) in [
        (65, "", "", true),
        (62, "", "", false),
        (0, "", "guard secret", false),
        (0, "guard secret", "", false),
        (65, "guard secret", "", false),
        (65, "", "guard secret", false),
    ] {
        let before = fixture.server.requests().len();
        fixture.server.runtime_fault(
            Action::PortGuard,
            Fault::Reply(Reply::json(
                200,
                json!({"exit_code":code, "stdout":stdout, "stderr":stderr, "truncated":false}),
            )),
        );
        let error = resolve(&fixture, &reference, PORT).await.unwrap_err();
        let expected = match invalid_port {
            true => matches!(error, Error::InvalidPort),
            false => matches!(error, Error::Internal(_)),
        };
        assert!(expected, "exit {code}: {error:?}");
        assert!(!format!("{error} {error:?}").contains("guard secret"));
        let calls = fixture.server.requests();
        assert_eq!(calls.len() - before, 2);
        assert!(calls.last().unwrap().path.ends_with("/exec"));
    }
}

#[tokio::test]
async fn ingress_checks_sleeping_idle_instance_with_one_guard_exec() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture.server.status(reference.as_str(), "sleeping");
    let result = resolve(&fixture, &reference, PORT).await.unwrap();
    assert_eq!(
        result.upstream_url(),
        "https://box0000001-4173-0123456789abcdef0123456789abcdef01234567.agent37.app/"
    );
    assert_eq!(fixture.server.runtime_actions(), [Action::PortGuard]);
    assert_eq!(fixture.server.requests().len(), 4);
}

/// Resolves an exact port through the shared ingress trait.
pub(super) async fn resolve(
    fixture: &Fixture,
    reference: &ProviderRef,
    port: u16,
) -> Result<PortIngress> {
    fixture
        .backend
        .port_ingress(BackendPortIngressRequest {
            sandbox_provider_ref: reference.clone(),
            port,
        })
        .await
}

/// Checks the typed availability error and backend identity.
pub(super) fn assert_unavailable(error: &Error, case: &str) {
    assert!(
        matches!(error, Error::BackendUnavailable { backend_id } if backend_id == BACKEND_ID),
        "{case}: {error:?}"
    );
}
