//! Boat lifecycle state and lifetime metadata through inspection and inventory.

use std::time::Duration;

use sandbox_interface::{ProviderRef, SandboxLifecycle, SandboxLifetime, SandboxState};
use serde_json::{Value, json};

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox},
    support::{fixture::Fixture, state::CAPTURE_SOURCE},
};

#[tokio::test]
async fn inspection_and_inventory_map_every_boat_state() {
    let fixture = Fixture::start().await;
    for (boat, shared) in [
        ("archived", SandboxState::Paused),
        ("init", SandboxState::Creating),
        ("provisioning", SandboxState::Creating),
        ("provisioned", SandboxState::Creating),
        ("cloning", SandboxState::Creating),
        ("ready", SandboxState::Ready),
        ("idle", SandboxState::Ready),
        ("running", SandboxState::Ready),
        ("archiving", SandboxState::Destroying),
        ("error", SandboxState::Failed),
        ("cancelled", SandboxState::Destroyed),
    ] {
        let mut row = idle_sandbox();
        row["state"] = json!(boat);
        assert_state(&fixture, row, shared, Some(SandboxLifetime::IdleAutoPause)).await;
    }
}

#[tokio::test]
async fn inspection_and_inventory_resolve_stop_status_retention_and_lifetime_metadata() {
    let fixture = Fixture::start().await;
    let idle = Some(SandboxLifetime::IdleAutoPause);
    for (state, stop, expected) in [
        ("ready", "pending", SandboxState::Destroying),
        ("running", "failing", SandboxState::Destroying),
        ("archived", "completed", SandboxState::Paused),
        ("ready", "completed", SandboxState::Ready),
        ("ready", "superseded", SandboxState::Ready),
        ("archiving", "superseded", SandboxState::Destroying),
        ("archived", "pending", SandboxState::Failed),
    ] {
        let mut row = idle_sandbox();
        row["state"] = json!(state);
        row["stop"] = json!({"status":stop});
        assert_state(&fixture, row, expected, idle).await;
    }

    for (state, snapshots, expired, expected) in [
        ("archived", Some(true), true, SandboxState::Destroyed),
        ("ready", Some(true), true, SandboxState::Failed),
        ("archived", None, false, SandboxState::Destroyed),
        ("ready", None, false, SandboxState::Ready),
        ("archived", Some(false), false, SandboxState::Failed),
        ("ready", Some(false), false, SandboxState::Failed),
    ] {
        let mut row = idle_sandbox();
        row["state"] = json!(state);
        row["snapshots"] = json!(snapshots);
        row["dataExpiredAt"] = json!(expired.then_some("2026-11-28T16:00:00Z"));
        assert_state(&fixture, row, expected, idle).await;
    }

    let one_shot = Some(SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(21_600),
    });
    for (state, seconds, snapshots, expected_lifetime, expected) in [
        ("ready", "21600", true, one_shot, SandboxState::Failed),
        (
            "archiving",
            "21600",
            false,
            one_shot,
            SandboxState::Destroying,
        ),
        (
            "archived",
            "21600",
            false,
            one_shot,
            SandboxState::Destroyed,
        ),
        ("ready", "021600", false, None, SandboxState::Ready),
        ("ready", "2592001", false, None, SandboxState::Ready),
    ] {
        let mut row = idle_sandbox();
        row["state"] = json!(state);
        row["snapshots"] = json!(snapshots);
        row["labels"]["sandbox.lifetime"] = json!("one_shot");
        row["labels"]["sandbox.ttl"] = json!(seconds);
        assert_state(&fixture, row, expected, expected_lifetime).await;
    }

    for labels in [
        json!({}),
        json!({"sandbox.lifetime":"unknown"}),
        json!({"sandbox.lifetime":"idle_auto_pause","sandbox.ttl":"900"}),
    ] {
        let mut row = idle_sandbox();
        row["state"] = json!("archived");
        row["labels"] = labels;
        assert_state(&fixture, row, SandboxState::Destroyed, None).await;
    }
}

async fn assert_state(
    fixture: &Fixture,
    mut row: Value,
    expected: SandboxState,
    lifetime: Option<SandboxLifetime>,
) {
    row["labels"]["sandbox.deployment"] = json!("state-test");
    let detail = format!(
        "{} with stop {}, snapshots {}, dataExpiredAt {}, and labels {}",
        row["state"], row["stop"], row["snapshots"], row["dataExpiredAt"], row["labels"]
    );
    put_sandbox(fixture, row);
    let provider = ProviderRef::new(CAPTURE_SOURCE);
    let inspected = fixture
        .backend
        .inspect_sandbox(provider.clone())
        .await
        .unwrap();
    assert_eq!(inspected.state, expected, "inspection: {detail}");
    let managed = fixture
        .backend
        .list_managed_sandboxes("state-test".to_owned())
        .await
        .unwrap();
    let [managed] = managed.as_slice() else {
        panic!("one managed sandbox expected")
    };
    assert_eq!(managed.provider_ref, provider);
    assert_eq!(managed.state, expected, "inventory: {detail}");
    assert_eq!(managed.lifetime, lifetime, "inventory: {detail}");
}
