//! Validation of credentials, origins, profiles, and deployment settings.

use std::collections::BTreeMap;

use super::Agent37AdapterConfig;
use crate::{
    Agent37AdapterError, Agent37InstanceType, Agent37Profile, Agent37Region,
    Agent37RuntimeConventions, Agent37Shape,
};

const KEY: &str = "credential-redaction-marker";

fn config(key: &str) -> Result<Agent37AdapterConfig, Agent37AdapterError> {
    let profile = Agent37Profile::new(
        "workspace-shell@2",
        Agent37InstanceType::Default,
        Agent37Region::Us,
        Agent37Shape::TwoByFour,
        4,
    )
    .unwrap();
    Agent37AdapterConfig::new(
        "test",
        key,
        BTreeMap::from([("general".to_owned(), profile)]),
    )
}

#[test]
fn validates_both_exact_https_origins_before_construction() {
    let config = config(KEY).unwrap();
    assert_eq!(config.control_origin().as_str(), "https://api.agent37.com/");
    assert_eq!(
        config.exec_origin().as_str(),
        "https://sandbox.agent37.app/"
    );
    for origin in [
        "http://localhost",
        "https://localhost/v1",
        "https://localhost/a/..",
        "https://localhost/%2e",
        "https://localhost?",
        "https://localhost/#fragment",
        "https://user:password@localhost",
        "https://@localhost",
        "https://localhost\\",
    ] {
        assert!(
            matches!(
                config.clone().with_origins(origin, "https://localhost"),
                Err(Agent37AdapterError::InvalidOrigin)
            ),
            "{origin}"
        );
        assert!(
            matches!(
                config.clone().with_origins("https://localhost", origin),
                Err(Agent37AdapterError::InvalidOrigin)
            ),
            "{origin}"
        );
    }
    let local = config
        .with_origins("https://127.0.0.1:1234/", "https://localhost:2345")
        .unwrap();
    assert_eq!(local.control_origin().port(), Some(1234));
    assert_eq!(local.exec_origin().port(), Some(2345));
}

#[test]
fn rejects_bad_api_keys_and_redacts_valid_keys() {
    for key in [
        String::new(),
        format!(" {KEY}"),
        format!("{KEY} "),
        format!("{KEY}\nvalue"),
    ] {
        let result = config(&key);
        assert!(matches!(result, Err(Agent37AdapterError::InvalidApiKey)));
        assert!(!format!("{result:?}").contains(KEY));
    }
    let config = config(KEY).unwrap();
    assert!(!format!("{config:?}").contains(KEY));
}

#[test]
fn create_timeout_accepts_bounded_overrides_for_vm_boots() {
    let config = config(KEY).unwrap();
    assert_eq!(config.create_timeout_seconds(), 900);
    for seconds in [0, 1801] {
        assert!(
            matches!(
                config.clone().with_create_timeout_seconds(seconds),
                Err(Agent37AdapterError::InvalidCreateTimeout)
            ),
            "{seconds}"
        );
    }
    assert_eq!(
        config
            .with_create_timeout_seconds(1800)
            .unwrap()
            .create_timeout_seconds(),
        1800
    );
}

#[test]
fn profiles_validate_workspace_template_region_disk_and_mount() {
    use Agent37AdapterError::{
        InvalidMountPath, InvalidTemplate, UnsupportedProfileSize, UnsupportedRegion,
    };
    use Agent37InstanceType::{Default, Performance, Vm};
    use Agent37Region::{ApSouth, Eu, Us};
    use Agent37Shape::{EightBySixtyFour, TwoByFour};

    for template in [
        "x",
        "agent37-base",
        "tenant/workspace",
        "workspace@latest",
        "workspace@0",
        "workspace@+2",
    ] {
        assert!(
            matches!(
                Agent37Profile::new(template, Default, Us, TwoByFour, 4),
                Err(InvalidTemplate)
            ),
            "{template}"
        );
    }
    assert!(matches!(
        Agent37Profile::new("workspace", Default, Eu, TwoByFour, 4),
        Err(UnsupportedRegion)
    ));
    assert!(matches!(
        Agent37Profile::new("workspace", Default, Us, EightBySixtyFour, 4),
        Err(UnsupportedProfileSize)
    ));
    assert!(matches!(
        Agent37Profile::new("workspace", Vm, Eu, TwoByFour, 61),
        Err(UnsupportedProfileSize)
    ));
    let profile =
        Agent37Profile::new("workspace@2", Performance, ApSouth, EightBySixtyFour, 100).unwrap();
    for path in [
        "relative",
        "/",
        "/work/..",
        "/work\0space",
        "/workspace/",
        "/run/../workspace",
        "//workspace",
        "/tmp",
        "/tmp/workspace",
        "/var/tmp",
        "/var/tmp/workspace",
    ] {
        assert!(
            matches!(profile.clone().with_mount_path(path), Err(InvalidMountPath)),
            "{path:?}"
        );
    }
    for path in [
        "/drives/me",
        "/tmp/root-owned/workspace",
        "/var/tmp/root-owned/workspace",
    ] {
        assert_eq!(
            profile.clone().with_mount_path(path).unwrap().mount_path,
            path
        );
    }
    let profile = profile.with_mount_path("/private-mount").unwrap();
    assert!(!format!("{profile:?}").contains("private-mount"));
}

#[test]
fn conventions_validate_deployment_values_and_hide_helper_path() {
    let defaults = Agent37RuntimeConventions::default();
    let invalid = [
        (
            defaults.clone().with_routing_domain("127.0.0.1"),
            "routing_domain",
        ),
        (
            defaults.clone().with_metadata_key_prefix("Bad-prefix"),
            "metadata_key_prefix",
        ),
        (
            defaults.clone().with_snapshot_name_prefix("agent37-"),
            "snapshot_name_prefix",
        ),
        (
            defaults.clone().with_idle_timeout_seconds(299),
            "idle_timeout_seconds",
        ),
        (
            defaults.clone().with_ingress_link_lifetime_seconds(604_801),
            "ingress_link_lifetime_seconds",
        ),
        (defaults.clone().with_accounts("node", "node"), "accounts"),
        (defaults.clone().with_accounts("root", "worker"), "accounts"),
        (
            defaults.clone().with_terminal_tag_prefix("terminal"),
            "terminal_tag_prefix",
        ),
        (
            defaults
                .clone()
                .with_screen_helper_path("/private/../screen"),
            "screen_helper_path",
        ),
        (
            defaults
                .clone()
                .with_image_process_names("over-fifteen-bytes", "worker"),
            "image_process_names",
        ),
    ];
    for (result, expected) in invalid {
        assert!(
            matches!(result, Err(Agent37AdapterError::InvalidConvention { field }) if field == expected),
            "{expected}"
        );
    }
    let settings = defaults
        .with_routing_domain("preview.example.invalid")
        .unwrap()
        .with_metadata_key_prefix("deployment_2")
        .unwrap()
        .with_snapshot_name_prefix("capture-")
        .unwrap()
        .with_idle_timeout_seconds(86_400)
        .unwrap()
        .with_ingress_link_lifetime_seconds(60)
        .unwrap()
        .with_accounts("controller", "worker")
        .unwrap()
        .with_terminal_tag_prefix("terminal.2-")
        .unwrap()
        .with_screen_helper_path("/private-helper")
        .unwrap()
        .with_image_process_names("helper", "agent")
        .unwrap();
    assert_eq!(settings.routing_domain(), "preview.example.invalid");
    assert_eq!(settings.metadata_key_prefix(), "deployment_2");
    assert_eq!(settings.snapshot_name_prefix(), "capture-");
    assert_eq!(settings.idle_timeout_seconds(), 86_400);
    assert_eq!(settings.ingress_link_lifetime_seconds(), 60);
    assert_eq!(settings.controller_account(), "controller");
    assert_eq!(settings.workload_account(), "worker");
    assert_eq!(settings.terminal_tag_prefix(), "terminal.2-");
    assert_eq!(settings.screen_helper_path(), "/private-helper");
    assert_eq!(settings.image_process_names(), ("helper", "agent"));
    assert!(!format!("{settings:?}").contains("private-helper"));
}
