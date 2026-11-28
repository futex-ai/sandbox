//! Boat port ingress requests and access checks through local HTTPS.

use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::{
    BackendPortIngressRequest, Error, PortIngress, PortIngressCredentialKind, ProviderRef, Result,
    SandboxPortIngress, SandboxState,
};
use serde_json::{Value, json};

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    support::{
        fixture::Fixture,
        state::{CAPTURE_SOURCE, Override, sandbox},
        wire::{CapturedRequest, Reply},
    },
};

pub(super) const PORT: u16 = 4173;
pub(super) const SIGNED_URL: &str =
    "https://preview-box-4173.on.boat.dev?_token=fixture-port-token";
pub(super) const TOKEN: &str = "fixture-port-token";

#[tokio::test]
async fn ingress_hosts_private_ports_with_configured_routing_and_stable_cookies() {
    let conventions = BoatRuntimeConventions::default()
        .with_routing_domain("preview.example.test")
        .unwrap()
        .with_ingress_localhost(true)
        .with_idle_timeout_seconds(700)
        .unwrap();
    let fixture = Fixture::start_with_conventions(conventions).await;
    seed_ready_sandbox(&fixture);

    let upstream = "https://preview-box-4173.preview.example.test/";
    let signed = "https://preview-box-4173.preview.example.test?_token=fixture-port-token";
    let other_upstream = "https://preview-box-4174.preview.example.test/";
    let other_signed = "https://preview-box-4174.preview.example.test/?_token=fixture-other-token";
    for (port, url) in [(PORT, signed), (PORT, signed), (4174, other_signed)] {
        override_host(&fixture, Reply::json(200, host_acknowledgment(port, url)));
    }

    let first = resolve(&fixture, PORT).await.unwrap();
    let repeated = resolve(&fixture, PORT).await.unwrap();
    let other = resolve(&fixture, 4174).await.unwrap();
    assert_eq!(first, repeated);
    assert_port(&first, upstream, TOKEN);
    assert_port(&other, other_upstream, "fixture-other-token");
    let diagnostic = format!("{first:?}");
    assert!(!diagnostic.contains("preview-box-4173.preview.example.test"));
    assert!(!diagnostic.contains(TOKEN));

    let requests = fixture.captured();
    assert_eq!(requests.len(), 9);
    for (requests, port) in requests.chunks_exact(3).zip([PORT, PORT, 4174]) {
        assert_ingress_requests(requests, &["GET", "PATCH", "POST"]);
        assert_eq!(requests[1].body, json!({"ttlSeconds":700}));
        assert_eq!(
            requests[2].body,
            json!({"port":port, "public":false, "localhost":true})
        );
    }
}

#[tokio::test]
async fn ingress_refuses_zero_and_each_reserved_port_before_dispatch() {
    let fixture = Fixture::start().await;
    for port in [0, 22, 6080, 8090, 8911].into_iter().chain(47984..=48010) {
        let result = resolve(&fixture, port).await;
        assert!(matches!(result, Err(Error::InvalidPort)), "port {port}");
    }
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn ingress_refuses_one_shot_and_unknown_lifetimes_without_mutation() {
    let fixture = Fixture::start().await;
    for (labels, snapshots) in [
        (
            json!({"sandbox.lifetime":"one_shot", "sandbox.ttl":"21600"}),
            false,
        ),
        (json!({"sandbox.lifetime":"unrecognized"}), true),
        (
            json!({"sandbox.lifetime":"idle_auto_pause", "sandbox.ttl":"900"}),
            true,
        ),
        (json!({}), true),
    ] {
        let before = fixture.captured().len();
        let scenario = format!("lifetime labels {labels}");
        let mut row = sandbox(CAPTURE_SOURCE, labels, snapshots);
        row["subdomain"] = json!("preview-box");
        put_sandbox(&fixture, row);

        assert_unavailable(resolve(&fixture, PORT).await.unwrap_err(), &scenario);
        assert_ingress_requests(&fixture.captured()[before..], &["GET"]);
    }
}

#[tokio::test]
async fn ingress_refuses_a_stopped_sandbox_before_mutation() {
    let fixture = Fixture::start().await;
    let mut row = idle_sandbox();
    row["subdomain"] = json!("preview-box");
    row["state"] = json!("archived");
    put_sandbox(&fixture, row);

    let result = resolve(&fixture, PORT).await;
    assert!(matches!(
        result,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Paused
        })
    ));
    assert_ingress_requests(&fixture.captured(), &["GET"]);
}

#[tokio::test]
async fn ingress_refuses_null_and_malformed_subdomains_before_hosting() {
    let fixture = Fixture::start().await;
    for label in [
        Value::Null,
        json!("ab"),
        json!("a".repeat(41)),
        json!("Preview-box"),
        json!("préview-box"),
        json!("preview.box"),
        json!("preview/box"),
        json!("-preview"),
        json!("preview-"),
        json!("preview--box"),
    ] {
        let before = fixture.captured().len();
        let scenario = format!("subdomain {label}");
        let mut row = idle_sandbox();
        row["subdomain"] = label;
        put_sandbox(&fixture, row);

        assert_unavailable(resolve(&fixture, PORT).await.unwrap_err(), &scenario);
        assert_ingress_requests(&fixture.captured()[before..], &["GET", "PATCH"]);
    }
}

pub(super) fn seed_ready_sandbox(fixture: &Fixture) {
    let mut row = idle_sandbox();
    row["subdomain"] = json!("preview-box");
    row["url"] = json!("https://ignored.example.test/");
    put_sandbox(fixture, row);
}

pub(super) async fn resolve(fixture: &Fixture, port: u16) -> Result<PortIngress> {
    fixture
        .backend
        .port_ingress(BackendPortIngressRequest {
            sandbox_provider_ref: ProviderRef::new(CAPTURE_SOURCE),
            port,
        })
        .await
}

pub(super) fn host_acknowledgment(port: u16, url: &str) -> Value {
    json!({"ok":true, "type":"port.hosted", "port":port, "url":url,
        "isProtected":true, "access":"private"})
}

pub(super) fn override_host(fixture: &Fixture, reply: Reply) {
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "POST".to_owned(),
        path: format!("{}/host", sandbox_path()),
        reply,
    });
}

pub(super) fn assert_ingress_requests(requests: &[CapturedRequest], methods: &[&str]) {
    assert_eq!(requests.len(), methods.len());
    let sandbox = sandbox_path();
    let host = format!("{sandbox}/host");
    for (request, method) in requests.iter().zip(methods) {
        assert_eq!(&request.method, method);
        let path = if *method == "POST" { &host } else { &sandbox };
        assert_eq!(&request.path, path);
    }
}

pub(super) fn assert_unavailable(error: Error, scenario: &str) {
    assert!(
        matches!(&error, Error::BackendUnavailable { backend_id } if backend_id == "boat"),
        "{scenario}: expected BackendUnavailable, got {error:?}"
    );
}

fn assert_port(ingress: &PortIngress, url: &str, token: &str) {
    assert_eq!(ingress.upstream_url(), url);
    let credential = ingress.credential().unwrap();
    assert_eq!(credential.kind(), PortIngressCredentialKind::Cookie);
    assert_eq!(credential.name(), "_port_auth");
    assert_eq!(credential.value(), token);
}
