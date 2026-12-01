//! Boat ingress rejects unsafe host replies and keeps secrets out of errors.

use sandbox_interface::{Error, ResourceKind};
use serde_json::json;

use super::{
    ingress_tests::{
        PORT, SIGNED_URL, TOKEN, assert_ingress_requests, assert_unavailable, host_acknowledgment,
        override_host, resolve, seed_ready_sandbox,
    },
    support::{fixture::Fixture, wire::Reply},
};

#[tokio::test]
async fn ingress_refuses_unsafe_urls_without_exposing_the_reply() {
    let fixture = Fixture::start().await;
    seed_ready_sandbox(&fixture);
    let host = "preview-box-4173.on.boat.dev";
    let authority = format!("https://{host}");
    let query = format!("_token={TOKEN}");
    for (scenario, url) in [
        ("host", format!("https://other.example.test/?{query}")),
        ("HTTPS port", format!("{authority}:444/?{query}")),
        ("scheme", format!("http://{host}/?{query}")),
        ("path", format!("{authority}/private?{query}")),
        ("fragment", format!("{authority}/?{query}#fragment")),
        ("user info", format!("https://user@{host}/?{query}")),
        ("duplicate token", format!("{authority}/?{query}&_token=")),
        ("missing token", format!("{authority}/?other={TOKEN}")),
        ("empty token", format!("{authority}/?_token=")),
        ("invalid cookie", format!("{authority}/?{query}%3B")),
        ("invalid URL", format!("not-a-url-{TOKEN}")),
    ] {
        let reply = Reply::json(200, host_acknowledgment(PORT, &url));
        let error = reject_host_reply(&fixture, reply, &url).await;
        assert_unavailable(error, scenario);
    }
}

#[tokio::test]
async fn ingress_refuses_a_wrong_port_or_unprotected_registration() {
    let fixture = Fixture::start().await;
    seed_ready_sandbox(&fixture);
    for (field, invalid_value) in [
        ("port", json!(4174)),
        ("isProtected", json!(false)),
        ("access", json!("public")),
    ] {
        let mut body = host_acknowledgment(PORT, SIGNED_URL);
        body[field] = invalid_value;
        let error = reject_host_reply(&fixture, Reply::json(200, body), SIGNED_URL).await;
        assert_unavailable(error, field);
    }
}

#[tokio::test]
async fn ingress_maps_host_refusals_to_shared_errors_without_leaking_details() {
    let fixture = Fixture::start().await;
    seed_ready_sandbox(&fixture);
    for (status, code, message) in [
        (400, "invalid_request", "50 hosted ports already registered"),
        (401, "unauthorized", "invalid API key"),
        (403, "inbound_closed", "inbound closed"),
        (404, "not_found", "sandbox disappeared"),
        (503, "unavailable", "temporary provider failure"),
    ] {
        let reply = Reply::json(
            status,
            json!({"ok":false, "type":"sandbox.error", "status":status, "code":code,
            "message":format!("{message}: {SIGNED_URL}"), "error":{
                "status":status, "code":code, "message":SIGNED_URL
            }}),
        );
        let error = reject_host_reply(&fixture, reply, SIGNED_URL).await;
        let matches = match status {
            400 => matches!(error, Error::InvalidPort),
            401 | 403 => matches!(
                error,
                Error::AccessDenied {
                    resource: ResourceKind::Sandbox
                }
            ),
            404 => matches!(
                error,
                Error::NotFound {
                    resource: ResourceKind::Sandbox
                }
            ),
            _ => matches!(&error, Error::BackendUnavailable { backend_id } if backend_id == "boat"),
        };
        assert!(matches, "HTTP {status} {code}: {error:?}");
    }
}

#[tokio::test]
async fn ingress_does_not_follow_a_host_redirect() {
    let fixture = Fixture::start().await;
    seed_ready_sandbox(&fixture);
    let redirect = format!("{}/api/v1/limits?_token={TOKEN}", fixture.origin);
    let mut reply = Reply::json(307, json!({"url":redirect}));
    reply
        .headers
        .push(("Location".to_owned(), redirect.clone()));
    let error = reject_host_reply(&fixture, reply, &redirect).await;
    assert_unavailable(error, "redirect");
}

async fn reject_host_reply(fixture: &Fixture, reply: Reply, sensitive_url: &str) -> Error {
    let before = fixture.captured().len();
    override_host(fixture, reply);
    let error = resolve(fixture, PORT).await.unwrap_err();
    let diagnostic = format!("{error} {error:?}");
    assert!(!diagnostic.contains(TOKEN));
    assert!(!diagnostic.contains(sensitive_url));
    assert!(!diagnostic.contains("fixture-key"));
    assert_ingress_requests(&fixture.captured()[before..], &["GET", "PATCH", "POST"]);
    error
}
