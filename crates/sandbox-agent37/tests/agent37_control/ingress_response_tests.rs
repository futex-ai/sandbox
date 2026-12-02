//! Exact signed URL response shapes and credential-free errors.

use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{Error, ResourceKind};
use serde_json::{Value, json};

use super::{
    ingress_tests::{PORT, assert_unavailable, resolve},
    support::{API_KEY, CREATED, Fixture, Reply, SIGNED_TOKEN, config, signed_url_reply},
};

const SIGNED_URL: &str =
    "https://box0000001-4173-0123456789abcdef0123456789abcdef01234567.agent37.app/";

#[tokio::test]
async fn ingress_rejects_nonexact_url_strings_without_exposing_secrets() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let host = &SIGNED_URL["https://".len()..SIGNED_URL.len() - 1];
    let authority = format!("https://{host}");
    for (case, url) in [
        (
            "wrong domain",
            SIGNED_URL.replace("agent37.app", "other.example.test"),
        ),
        (
            "wrong instance",
            SIGNED_URL.replace("box0000001", "box0000002"),
        ),
        ("wrong host port", SIGNED_URL.replace("-4173-", "-4174-")),
        (
            "short token",
            SIGNED_URL.replace(SIGNED_TOKEN, &SIGNED_TOKEN[..39]),
        ),
        (
            "uppercase token",
            SIGNED_URL.replace(SIGNED_TOKEN, &SIGNED_TOKEN.to_ascii_uppercase()),
        ),
        ("wrong scheme", format!("http://{host}/")),
        ("explicit 443", format!("{authority}:443/")),
        ("path", format!("{authority}/preview")),
        ("query", format!("{authority}/?key=secret")),
        ("fragment", format!("{authority}/#secret")),
        ("missing slash", authority.clone()),
        ("user information", format!("https://user@{host}/")),
    ] {
        fixture
            .server
            .signed_url_reply(signed_url_reply(200, &url, PORT, CREATED + 3600));
        let error = resolve(&fixture, &reference, PORT).await.unwrap_err();
        assert_unavailable(&error, case);
        let diagnostic = format!("{error} {error:?}");
        for secret in [SIGNED_TOKEN, &url, signed_token_from(&url)] {
            assert!(!diagnostic.contains(secret), "{case}: exposed credential");
        }
    }
}

#[tokio::test]
async fn ingress_rejects_missing_or_conflicting_routing_mirrors_without_exposing_secrets() {
    const OTHER_TOKEN: &str = "fedcba9876543210fedcba9876543210fedcba98";

    let conventions = Agent37RuntimeConventions::default()
        .with_routing_domain("preview.example.test")
        .unwrap();
    let fixture =
        Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await;
    let reference = fixture.running().await;
    let mirror = SIGNED_URL.replace("agent37.app", "preview.example.test");
    let conflicting_mirror = mirror.replace(SIGNED_TOKEN, OTHER_TOKEN);
    for (case, domain_urls) in [
        ("missing routing mirror", vec![]),
        (
            "conflicting routing mirrors",
            vec![mirror.as_str(), conflicting_mirror.as_str()],
        ),
    ] {
        fixture.server.signed_url_reply(Reply::json(
            200,
            json!({
                "url": SIGNED_URL,
                "domain_urls": domain_urls,
                "port": 4173,
                "expires_at": CREATED + 3600
            }),
        ));
        let error = resolve(&fixture, &reference, PORT).await.expect_err(case);
        assert_unavailable(&error, case);
        let diagnostic = format!("{error} {error:?}");
        for secret in [
            SIGNED_URL,
            &mirror,
            &conflicting_mirror,
            SIGNED_TOKEN,
            OTHER_TOKEN,
        ] {
            assert!(!diagnostic.contains(secret), "{case}: exposed credential");
        }
    }
}

#[tokio::test]
async fn ingress_checks_the_echoed_port_and_rejects_malformed_response_fields() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let valid = json!({"url":SIGNED_URL, "port":4173, "expires_at":CREATED + 3600});
    fixture
        .server
        .signed_url_reply(Reply::json(200, valid.clone()));
    let result = resolve(&fixture, &reference, PORT).await.unwrap();
    assert_eq!(result.upstream_url(), SIGNED_URL);

    for (field, value) in [
        ("port", Some(json!(4174))),
        ("port", Some(json!("4173"))),
        ("port", None),
        ("url", Some(json!(5))),
        ("url", None),
        ("domain_urls", Some(json!([SIGNED_URL, 5]))),
        ("expires_at", Some(json!(1800003600.5))),
        ("expires_at", None),
    ] {
        let mut response = valid.clone();
        set_field(&mut response, field, value);
        fixture.server.signed_url_reply(Reply::json(200, response));
        let error = resolve(&fixture, &reference, PORT).await.expect_err(field);
        assert_unavailable(&error, field);
        let diagnostic = format!("{error} {error:?}");
        assert!(!diagnostic.contains(SIGNED_URL));
        assert!(!diagnostic.contains(SIGNED_TOKEN));
    }
}

#[tokio::test]
async fn ingress_maps_mint_refusals_without_exposing_provider_messages() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (status, code) in [
        (404, "not_found"),
        (409, "try_again"),
        (400, "invalid_request"),
    ] {
        fixture.server.signed_url_reply(Reply::error(status, code));
        let error = resolve(&fixture, &reference, PORT).await.unwrap_err();
        let expected = match status {
            404 => matches!(
                error,
                Error::NotFound {
                    resource: ResourceKind::Sandbox
                }
            ),
            _ => matches!(error, Error::BackendUnavailable { .. }),
        };
        assert!(expected, "status {status}: {error:?}");
        let diagnostic = format!("{error} {error:?}");
        assert!(!diagnostic.contains(API_KEY));
        assert!(!diagnostic.contains("/private-error-path"));
    }
    assert_eq!(
        fixture
            .server
            .requests()
            .iter()
            .filter(|call| call.path.ends_with("/signed-url"))
            .count(),
        3
    );
}

fn set_field(response: &mut Value, field: &str, value: Option<Value>) {
    match value {
        Some(value) => response[field] = value,
        None => {
            response.as_object_mut().unwrap().remove(field);
        }
    }
}

fn signed_token_from(url: &str) -> &str {
    url.split_once("-4173-")
        .or_else(|| url.split_once("-4174-"))
        .unwrap()
        .1
        .split('.')
        .next()
        .unwrap()
}
