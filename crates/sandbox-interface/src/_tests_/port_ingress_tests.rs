//! Secret-safe port-ingress value coverage.

use super::{
    PortIngress, PortIngressCredential, PortIngressCredentialError, PortIngressCredentialKind,
};

#[test]
fn ingress_debug_output_redacts_provider_url_and_credential() {
    let credentials = [
        PortIngressCredential::header("provider-auth", "traffic-token-secret")
            .expect("header credential"),
        PortIngressCredential::cookie("provider-auth", "traffic-token-secret")
            .expect("cookie credential"),
    ];
    for credential in credentials {
        let ingress = PortIngress::new("https://4173-provider-secret.example", Some(credential));

        let debug = format!("{ingress:?}");

        assert!(debug.contains("provider-auth"));
        assert!(!debug.contains("provider-secret"));
        assert!(!debug.contains("traffic-token-secret"));
    }
}

#[test]
fn ingress_values_are_available_only_through_explicit_accessors() {
    let ingress = PortIngress::new(
        "https://4173-provider.example",
        Some(
            PortIngressCredential::header("provider-auth", "traffic-token")
                .expect("header credential"),
        ),
    );

    assert_eq!(ingress.upstream_url(), "https://4173-provider.example");
    let credential = ingress.credential().expect("credential");
    assert_eq!(credential.kind(), PortIngressCredentialKind::Header);
    assert_eq!(credential.name(), "provider-auth");
    assert_eq!(credential.value(), "traffic-token");
    assert_eq!(credential.merge_cookie_header("session=1"), None);
}

#[test]
fn cookie_credential_renders_into_an_empty_header() {
    let credential =
        PortIngressCredential::cookie("__Host-port", "traffic-token==").expect("cookie credential");

    assert_eq!(credential.kind(), PortIngressCredentialKind::Cookie);
    assert_eq!(credential.name(), "__Host-port");
    assert_eq!(credential.value(), "traffic-token==");
    assert_eq!(
        credential.merge_cookie_header("").as_deref(),
        Some("__Host-port=traffic-token=="),
    );
}

#[test]
fn cookie_credential_replaces_only_same_name_cookies() {
    let credential = PortIngressCredential::cookie("port-auth", "\"traffic-token==\"")
        .expect("cookie credential");

    for (forwarded, expected) in [
        (
            "session=abc==; theme=dark",
            "session=abc==; theme=dark; port-auth=\"traffic-token==\"",
        ),
        (
            "port-auth=stale; session=abc==;\tPort-Auth=separate;port-auth = old",
            "session=abc==; Port-Auth=separate; port-auth=\"traffic-token==\"",
        ),
    ] {
        assert_eq!(
            credential.merge_cookie_header(forwarded).as_deref(),
            Some(expected),
            "forwarded cookies {forwarded:?}",
        );
    }
}

#[test]
fn credential_constructors_reject_invalid_names() {
    let invalid = Err(PortIngressCredentialError::InvalidName);
    for name in ["", "bad name", "bad;name", "bad=name", "café"] {
        assert_eq!(
            PortIngressCredential::header(name, "token"),
            invalid,
            "header name {name:?}",
        );
        assert_eq!(
            PortIngressCredential::cookie(name, "token"),
            invalid,
            "cookie name {name:?}",
        );
    }
    assert_eq!(
        PortIngressCredential::header("cOoKiE", "port-auth=token"),
        Err(PortIngressCredentialError::CookieHeader),
    );
}

#[test]
fn credential_constructors_reject_values_that_add_fields() {
    let invalid = Err(PortIngressCredentialError::InvalidValue);
    assert_eq!(
        PortIngressCredential::header("provider-auth", "token\r\nx-other: field"),
        invalid,
    );
    assert_eq!(
        PortIngressCredential::cookie("port-auth", "token; session=changed"),
        invalid,
    );
}
