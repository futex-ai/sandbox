//! Agent37 state table and one-shot deadline arithmetic.

use std::time::Duration;

use sandbox_interface::{SandboxLifetime, SandboxState};
use serde_json::json;
use unimock::{MockFn, Unimock};

use super::{FailureReason, Instance, InstanceState, classify, state};
use crate::backend::clock::Agent37ClockMock;
use crate::error::Error;

fn row(status: &str, created: u64) -> Instance {
    serde_json::from_value(json!({
        "id": "box0000001",
        "status": status,
        "template": "workspace",
        "type": "default",
        "region": "us",
        "mount_path": "/workspace",
        "resources": {"cpu": 2, "memory": 4, "disk": 4},
        "metadata": null,
        "created": created,
        "auto_sleep": true,
        "idle_timeout_seconds": 900,
        "auto_delete_seconds": null,
        "network": "allow-all",
        "public_ports": []
    }))
    .unwrap()
}

#[test]
fn maps_every_provider_state_and_fails_paused_one_shots() {
    use SandboxState::*;

    let clock = Unimock::new(
        Agent37ClockMock::unix_seconds
            .each_call(unimock::matching!())
            .returns(59_u64),
    );
    let one_shot = SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(60),
    };
    for (status, idle, bounded) in [
        ("running", Ready, Ready),
        ("provisioning", Creating, Creating),
        ("starting", Creating, Creating),
        ("restarting", Creating, Creating),
        ("updating", Creating, Creating),
        ("sleeping", Paused, Failed),
        ("waking", Paused, Failed),
        ("stopping", Paused, Failed),
        ("stopped", Paused, Failed),
        ("failed", Failed, Failed),
        ("deleting", Destroying, Destroying),
        ("deleted", Destroyed, Destroyed),
    ] {
        let instance = row(status, 0);
        assert_eq!(
            state(
                &instance,
                Some(SandboxLifetime::IdleAutoPause),
                &clock,
                false
            )
            .unwrap(),
            idle,
            "{status}"
        );
        assert_eq!(
            state(&instance, Some(one_shot), &clock, false).unwrap(),
            bounded,
            "{status}"
        );
    }
}

#[test]
fn retains_distinct_reasons_for_failed_sandbox_states() {
    let clock = Unimock::new(
        Agent37ClockMock::unix_seconds
            .each_call(unimock::matching!())
            .returns(59_u64),
    );
    let one_shot = Some(SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(60),
    });
    for (status, lifetime, conflict, reason) in [
        ("failed", None, false, FailureReason::Provider),
        ("running", None, true, FailureReason::SettingsConflict),
        ("sleeping", one_shot, false, FailureReason::PausedOneShot),
        ("sleeping", one_shot, true, FailureReason::SettingsConflict),
    ] {
        let classified = classify(&row(status, 0), lifetime, &clock, conflict).unwrap();
        assert_eq!(classified, InstanceState::Failed(reason), "{status}");
        assert_eq!(classified.sandbox_state(), SandboxState::Failed, "{status}");
    }
}

#[test]
fn one_shot_deadline_uses_provider_creation_time_and_checked_arithmetic() {
    let lifetime = Some(SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(60),
    });
    for (now, expected) in [
        (159_u64, SandboxState::Ready),
        (160, SandboxState::Destroying),
        (161, SandboxState::Destroying),
    ] {
        let clock = Unimock::new(
            Agent37ClockMock::unix_seconds
                .each_call(unimock::matching!())
                .returns(now),
        );
        assert_eq!(
            state(&row("running", 100), lifetime, &clock, false).unwrap(),
            expected
        );
    }
    let clock = Unimock::new(());
    assert!(matches!(
        state(&row("running", u64::MAX), lifetime, &clock, false),
        Err(Error::Unavailable)
    ));
}
