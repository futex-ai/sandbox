//! Configuration and deployment conventions are validated before dispatch.

use std::collections::BTreeMap;

use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxAdapterError, InstaboxRuntimeConventions, InstaboxSize,
};

use super::support::fixture::{config, profile};

#[test]
fn rejects_urls_that_are_not_bare_https_origins() {
    for origin in [
        "http://localhost",
        "https://",
        "https://user:secret@localhost",
        "https://@localhost",
        "https://localhost/v1",
        "https://localhost/extra/..",
        "https://localhost/%2e",
        "https://localhost\\",
        "https://localhost/?query=value",
        "https://localhost/#fragment",
        " https://localhost",
        "https://localhost ",
        "https://local\thost",
    ] {
        let result = config("fixture-key").with_api_origin(origin);
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "{origin:?} produced {result:?}"
        );
    }
}

#[test]
fn defaults_to_the_api_origin_and_stores_overrides_without_a_slash() {
    let config = config("fixture-key");
    assert_eq!(config.api_origin(), "https://api.instabox.sh");
    let local = config.with_api_origin("https://[::1]:8443/").unwrap();
    assert_eq!(local.api_origin(), "https://[::1]:8443");
}

#[test]
fn rejects_api_keys_outside_visible_ascii() {
    for key in [
        "",
        " key",
        "key ",
        "two words",
        "key\r\nextra",
        "key\u{7f}",
        "clé",
    ] {
        let result = InstaboxAdapterConfig::new(
            "instabox",
            key,
            [("general".to_owned(), profile())].into(),
            InstaboxRuntimeConventions::new("template").unwrap(),
        );
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "accepted {key:?}"
        );
    }
}

#[test]
fn rejects_invalid_backend_identity() {
    for backend_id in ["", " backend", "backend ", &"b".repeat(257)] {
        let result = InstaboxAdapterConfig::new(
            backend_id,
            "fixture-key",
            [("general".to_owned(), profile())].into(),
            InstaboxRuntimeConventions::new("template").unwrap(),
        );
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "accepted {backend_id:?}"
        );
    }
}

#[test]
fn rejects_profiles_with_invalid_names_or_counts() {
    let too_many = (0..33)
        .map(|n| (format!("profile-{n}"), profile()))
        .collect();
    for profiles in [
        BTreeMap::new(),
        [("invalid profile".to_owned(), profile())].into(),
        too_many,
    ] {
        let result = InstaboxAdapterConfig::new(
            "instabox",
            "fixture-key",
            profiles,
            InstaboxRuntimeConventions::new("template").unwrap(),
        );
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "{result:?}"
        );
    }
}

#[test]
fn rejects_profiles_that_require_restricted_egress() {
    let mut closed = profile();
    closed.allow_public_egress = false;
    let mut deny = profile();
    deny.denied_destinations.push("10.0.0.0/8".to_owned());
    for profile in [closed, deny] {
        let result = InstaboxAdapterConfig::new(
            "instabox",
            "fixture-key",
            [("general".to_owned(), profile)].into(),
            InstaboxRuntimeConventions::new("template").unwrap(),
        );
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "{result:?}"
        );
    }
}

#[test]
fn provider_size_round_trips_only_canonical_positive_counts() {
    let size: InstaboxSize = "4vcpu-8192mib".parse().unwrap();
    assert_eq!(size.vcpus(), 4);
    assert_eq!(size.mem_mib(), 8192);
    assert_eq!(size.provider_name(), "4vcpu-8192mib");
    assert!(matches!(
        InstaboxSize::new(4, 0),
        Err(InstaboxAdapterError::InvalidRequest)
    ));
    for name in [
        "04vcpu-8192mib",
        "4vcpu-08192mib",
        "+4vcpu-8192mib",
        "0vcpu-8192mib",
        "4vcpu-8192MiB",
        "4294967296vcpu-8mib",
    ] {
        assert!(
            matches!(
                name.parse::<InstaboxSize>(),
                Err(InstaboxAdapterError::InvalidRequest)
            ),
            "accepted {name:?}"
        );
    }
}

#[test]
fn template_selector_requires_valid_id_and_version_components() {
    let conventions = InstaboxRuntimeConventions::new("base.Template_1").unwrap();
    assert_eq!(conventions.template_selector(), "base.Template_1");
    let versioned = conventions.clone().with_template_version("v2.1").unwrap();
    assert_eq!(versioned.template_selector(), "base.Template_1@v2.1");
    for part in [
        "",
        "base@v1",
        "-leading",
        "has spaces",
        "x/y",
        &"a".repeat(129),
    ] {
        assert!(
            matches!(
                InstaboxRuntimeConventions::new(part),
                Err(InstaboxAdapterError::InvalidRequest)
            ),
            "accepted template {part:?}"
        );
        assert!(
            matches!(
                conventions.clone().with_template_version(part),
                Err(InstaboxAdapterError::InvalidRequest)
            ),
            "accepted version {part:?}"
        );
    }
}

#[test]
fn idle_timeout_requires_whole_minutes_in_the_provider_range() {
    let conventions = InstaboxRuntimeConventions::new("template").unwrap();
    assert_eq!(conventions.idle_timeout_seconds(), 1800);
    assert_eq!(
        conventions
            .clone()
            .with_idle_timeout_seconds(300)
            .unwrap()
            .idle_timeout_seconds(),
        300
    );
    for seconds in [0, 299, 301, 1860] {
        assert!(
            matches!(
                conventions.clone().with_idle_timeout_seconds(seconds),
                Err(InstaboxAdapterError::InvalidRequest)
            ),
            "accepted {seconds} seconds"
        );
    }
}

#[test]
fn deployment_conventions_keep_neutral_defaults_and_reject_unsafe_overrides() {
    let conventions = InstaboxRuntimeConventions::new("template").unwrap();
    assert_eq!(conventions.routing_domain(), "instabox.tech");
    assert_eq!(conventions.terminal_tag_prefix(), "sandbox-terminal-");
    assert_eq!(
        conventions.screen_helper_path(),
        "/usr/local/bin/sandbox-screen"
    );
    assert_eq!(conventions.image_helper_process_name(), "sandbox-helper");
    assert_eq!(conventions.image_agent_process_name(), "sandbox-agent");
    let custom = conventions
        .clone()
        .with_routing_domain("Preview.Example")
        .unwrap();
    assert_eq!(custom.routing_domain(), "preview.example");
    for result in [
        conventions.clone().with_routing_domain("127.0.0.1"),
        conventions.clone().with_terminal_tag_prefix("no-delimiter"),
        conventions
            .clone()
            .with_screen_helper_path("/opt/../bin/helper"),
        conventions.with_image_process_names("too-long-process-name", "agent"),
    ] {
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "{result:?}"
        );
    }
}

#[test]
fn config_debug_hides_key_identifiers_and_screen_helper_path() {
    let conventions = InstaboxRuntimeConventions::new("private-template")
        .unwrap()
        .with_template_version("private-version")
        .unwrap()
        .with_screen_helper_path("/opt/private-helper")
        .unwrap();
    let config = InstaboxAdapterConfig::new(
        "private-backend",
        "private-api-key",
        [("private-profile".to_owned(), profile())].into(),
        conventions,
    )
    .unwrap();
    let debug = format!("{config:?}");
    for private in [
        "private-api-key",
        "private-backend",
        "private-template",
        "private-version",
        "private-profile",
        "/opt/private-helper",
    ] {
        assert!(!debug.contains(private), "configuration exposed {private}");
    }
}
