//! Boat convention validation and redaction.

use crate::{BoatAdapterConfig, BoatProfile, BoatRuntimeConventions, error::Error};

#[test]
fn boat_config_supplies_defaults_and_keeps_valid_overrides() {
    let config = BoatAdapterConfig::new(
        "boat",
        "https://boat.dev",
        "fixture-key",
        [(
            "general".to_owned(),
            BoatProfile {
                provider_size: "default".to_owned(),
                allow_public_egress: true,
                denied_destinations: Vec::new(),
            },
        )]
        .into(),
    )
    .unwrap();
    let defaults = config.runtime_conventions();
    assert_eq!(defaults.routing_domain(), "on.boat.dev");
    assert!(!defaults.ingress_localhost());
    assert_eq!(defaults.idle_timeout_seconds(), 900);
    assert_eq!(defaults.terminal_tag_prefix(), "sandbox-terminal-");
    assert_eq!(
        defaults.screen_helper_path(),
        "/usr/local/bin/sandbox-screen"
    );
    assert_eq!(defaults.image_helper_process_name(), "sandbox-helper");
    assert_eq!(defaults.image_agent_process_name(), "sandbox-agent");

    let conventions = defaults
        .clone()
        .with_routing_domain("Ports.Example.test")
        .unwrap()
        .with_ingress_localhost(true)
        .with_idle_timeout_seconds(2_592_000)
        .unwrap()
        .with_terminal_tag_prefix("work.terminal_v2-")
        .unwrap()
        .with_screen_helper_path("/opt/bin/private-screen-helper")
        .unwrap()
        .with_image_process_names("image-helper", "agent_v2")
        .unwrap();
    let config = config.with_runtime_conventions(conventions.clone());
    assert_eq!(config.runtime_conventions(), &conventions);
    assert_eq!(conventions.routing_domain(), "ports.example.test");
    assert!(conventions.ingress_localhost());
    assert_eq!(conventions.idle_timeout_seconds(), 2_592_000);
    assert_eq!(conventions.terminal_tag_prefix(), "work.terminal_v2-");
    assert_eq!(
        conventions.screen_helper_path(),
        "/opt/bin/private-screen-helper"
    );
    assert_eq!(conventions.image_helper_process_name(), "image-helper");
    assert_eq!(conventions.image_agent_process_name(), "agent_v2");
    let debug = format!("{config:?} {conventions:?}");
    assert!(!debug.contains("private-screen-helper"));
    assert!(!debug.contains("fixture-key"));
}

#[test]
fn routing_domain_rejects_non_dns_host_suffixes() {
    let long_label = format!("{}.test", "a".repeat(64));
    let long_domain = format!("{0}.{0}.{0}.{0}", "a".repeat(63));
    for domain in [
        "",
        "ports.example.test.",
        "ports..test",
        "-ports.test",
        "ports-.test",
        "https://ports.test",
        "ports.test:443",
        "ports.test/route",
        "ports_test",
        "127.0.0.1",
        "0x7f000001",
        "[::1]",
        &long_label,
        &long_domain,
    ] {
        assert!(
            matches!(
                BoatRuntimeConventions::default().with_routing_domain(domain),
                Err(Error::InvalidRequest)
            ),
            "{domain}"
        );
    }
}

#[test]
fn idle_timeout_rejects_zero_and_more_than_thirty_days() {
    for seconds in [0, 2_592_001, u32::MAX] {
        assert!(matches!(
            BoatRuntimeConventions::default().with_idle_timeout_seconds(seconds),
            Err(Error::InvalidRequest)
        ));
    }
    let minimum = BoatRuntimeConventions::default()
        .with_idle_timeout_seconds(1)
        .unwrap();
    assert_eq!(minimum.idle_timeout_seconds(), 1);
}

#[test]
fn terminal_tags_reject_missing_delimiters_and_unsafe_characters() {
    let too_long = format!("{}-", "a".repeat(255));
    for prefix in [
        "",
        "terminal",
        "a/b-",
        "some tag-",
        "terminal\n-",
        &too_long,
    ] {
        assert!(
            matches!(
                BoatRuntimeConventions::default().with_terminal_tag_prefix(prefix),
                Err(Error::InvalidRequest)
            ),
            "{prefix:?}"
        );
    }
}

#[test]
fn screen_helpers_require_an_absolute_path_without_dot_segments() {
    let too_long = format!("/{}", "a".repeat(255));
    for path in [
        "",
        "/",
        "bin/screen",
        "/opt/../screen",
        "/opt/./screen",
        "/opt//screen",
        "/opt/screen/",
        "/opt/screen helper",
        "/opt/screen\0",
        &too_long,
    ] {
        assert!(
            matches!(
                BoatRuntimeConventions::default().with_screen_helper_path(path),
                Err(Error::InvalidRequest)
            ),
            "{path:?}"
        );
    }
}

#[test]
fn both_image_cleanup_names_require_safe_process_names() {
    for name in ["", ".", "..", "a/b", "a b", "agent\n", "sixteen-byte-bin"] {
        assert!(
            matches!(
                BoatRuntimeConventions::default().with_image_process_names(name, "safe-agent"),
                Err(Error::InvalidRequest)
            ),
            "helper {name:?}"
        );
        assert!(
            matches!(
                BoatRuntimeConventions::default().with_image_process_names("safe-helper", name),
                Err(Error::InvalidRequest)
            ),
            "agent {name:?}"
        );
    }
}
