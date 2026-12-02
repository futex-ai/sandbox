//! Exact signed URL response shapes and credential-free errors.

use std::sync::Arc;

use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{Error, ResourceKind};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::{
    ingress_tests::{PORT, assert_unavailable, resolve},
    support::{
        API_KEY, BACKEND_ID, CREATED, Fixture, Reply, SIGNED_TOKEN, config, signed_url_reply,
    },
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
async fn ingress_confirms_echoed_port_and_expiration_and_rejects_malformed_fields() {
    let ttl = 600;
    let conventions = Agent37RuntimeConventions::default()
        .with_ingress_link_lifetime_seconds(ttl)
        .unwrap();
    let fixture =
        Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await;
    let reference = fixture.running().await;
    let latest = CREATED + u64::from(ttl) + 60;
    let valid = json!({"url":SIGNED_URL, "port":4173, "expires_at":latest});
    let mint = Arc::new(Notify::new());
    fixture.set_time(CREATED - 1);
    fixture
        .server
        .signed_url_reply(Reply::json(200, valid.clone()).after(Some(mint.clone())));
    let result = resolve(&fixture, &reference, PORT);
    tokio::pin!(result);
    tokio::select! {
        early = &mut result => panic!("ingress returned before the mint reply: {early:?}"),
        () = fixture.server.wait_requests(4) => {}
    }
    fixture.set_time(CREATED);
    mint.notify_one();
    let result = result.await;
    assert!(
        matches!(&result, Ok(ingress) if ingress.upstream_url() == SIGNED_URL),
        "link at the upper expiration bound: {result:?}"
    );

    for (case, field, value) in [
        ("wrong echoed port", "port", Some(json!(4174))),
        ("string port", "port", Some(json!("4173"))),
        ("missing port", "port", None),
        ("numeric URL", "url", Some(json!(5))),
        ("missing URL", "url", None),
        (
            "numeric mirror",
            "domain_urls",
            Some(json!([SIGNED_URL, 5])),
        ),
        (
            "fractional expiration",
            "expires_at",
            Some(json!(1800003600.5)),
        ),
        ("missing expiration", "expires_at", None),
        ("expires at receipt", "expires_at", Some(json!(CREATED))),
        (
            "expires in five seconds",
            "expires_at",
            Some(json!(CREATED + 5)),
        ),
        (
            "exceeds TTL and tolerance",
            "expires_at",
            Some(json!(latest + 1)),
        ),
    ] {
        let mut response = valid.clone();
        set_field(&mut response, field, value);
        fixture.server.signed_url_reply(Reply::json(200, response));
        let result = resolve(&fixture, &reference, PORT).await;
        assert!(
            matches!(&result, Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID),
            "{case}: {result:?}"
        );
        let error = result.unwrap_err();
        let diagnostic = format!("{error} {error:?}");
        assert!(!diagnostic.contains(SIGNED_URL), "{case}: exposed URL");
        assert!(!diagnostic.contains(SIGNED_TOKEN), "{case}: exposed token");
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
