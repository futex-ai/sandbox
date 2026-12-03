//! Snapshot recovery identity, lookup, and deletion contracts.

use sandbox_instabox::control::api::InstaboxControlApi;
use sandbox_interface::{
    BackendInspectSnapshotRequest, BackendSnapshot, BackendSnapshotInventory,
    BackendSnapshotRecovery, Error, ProviderRef, ResourceKind, SandboxSnapshots, SnapshotState,
};
use serde_json::json;
use uuid::Uuid;

use super::support::{
    fixture::Fixture,
    requests::{CAPTURE_NAME, OTHER_ID, snapshot_request},
    snapshots::{
        CAPTURED_SNAPSHOT_ID, INVALID_SNAPSHOT_OPERATION_MARKER, OTHER_SNAPSHOT_OPERATION_MARKER,
        SNAPSHOT_LIST_PATH, SNAPSHOT_OPERATION_MARKER, SNAPSHOT_PATH, snapshot,
        snapshot_with_description,
    },
    state::{MACHINE_ID, SNAPSHOT_ID},
    wire::Reply,
};

#[tokio::test]
async fn snapshot_absence_remains_in_progress_and_inventory_is_empty() {
    let fixture = Fixture::start().await;
    fixture.put_snapshot(snapshot(SNAPSHOT_ID, "other-name", MACHINE_ID, "ready"));
    let backend = fixture.backend();
    let recovered = backend.recover_snapshot_create(snapshot_request()).await;
    assert!(
        matches!(recovered, Ok(BackendSnapshotRecovery::InProgress)),
        "{recovered:?}"
    );
    let inventory = backend
        .snapshot_inventory(ProviderRef::new(MACHINE_ID), CAPTURE_NAME.to_owned())
        .await;
    assert!(
        matches!(inventory, Ok(ref value) if value.snapshots.is_empty()),
        "{inventory:?}"
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [("GET", SNAPSHOT_LIST_PATH), ("GET", SNAPSHOT_LIST_PATH),]
    );
}

#[tokio::test]
async fn snapshot_recovery_fences_wrong_sources_and_multiple_matches() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let marker = Some(SNAPSHOT_OPERATION_MARKER);
    let mut mismatches = Vec::new();
    for (source, description, include_in_inventory) in [
        (OTHER_ID, marker, false),
        (MACHINE_ID, None, false),
        (MACHINE_ID, Some(INVALID_SNAPSHOT_OPERATION_MARKER), false),
        (MACHINE_ID, Some(OTHER_SNAPSHOT_OPERATION_MARKER), true),
    ] {
        fixture.put_snapshot(snapshot_with_description(
            SNAPSHOT_ID,
            CAPTURE_NAME,
            source,
            "ready",
            description,
        ));
        let recovered = backend.recover_snapshot_create(snapshot_request()).await;
        if !matches!(
            recovered,
            Ok(BackendSnapshotRecovery::ReconciliationRequired)
        ) {
            mismatches.push(format!("recovery {source} {description:?}: {recovered:?}"));
        }
        let inventory = backend
            .snapshot_inventory(ProviderRef::new(MACHINE_ID), CAPTURE_NAME.to_owned())
            .await;
        let inventory_matches = match &inventory {
            Ok(value) => include_in_inventory && value.snapshots == [ProviderRef::new(SNAPSHOT_ID)],
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None,
            }) => !include_in_inventory,
            _ => false,
        };
        if !inventory_matches {
            mismatches.push(format!("inventory {source} {description:?}: {inventory:?}"));
        }
    }

    for id in [SNAPSHOT_ID, CAPTURED_SNAPSHOT_ID] {
        fixture.put_snapshot(snapshot_with_description(
            id,
            CAPTURE_NAME,
            MACHINE_ID,
            "ready",
            marker,
        ));
    }
    let recovered = backend.recover_snapshot_create(snapshot_request()).await;
    assert!(
        matches!(
            recovered,
            Ok(BackendSnapshotRecovery::ReconciliationRequired)
        ),
        "{recovered:?}"
    );
    let inventory = backend
        .snapshot_inventory(ProviderRef::new(MACHINE_ID), CAPTURE_NAME.to_owned())
        .await;
    assert!(
        matches!(inventory, Ok(ref value) if value == &BackendSnapshotInventory {
            snapshots: vec![ProviderRef::new(SNAPSHOT_ID), ProviderRef::new(CAPTURED_SNAPSHOT_ID)],
        }),
        "{inventory:?}"
    );
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn pending_snapshot_stays_in_progress_and_failed_snapshot_retains_its_id() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let marker = Some(SNAPSHOT_OPERATION_MARKER);
    fixture.put_snapshot(snapshot_with_description(
        SNAPSHOT_ID,
        CAPTURE_NAME,
        MACHINE_ID,
        "pending",
        marker,
    ));
    let pending = backend.recover_snapshot_create(snapshot_request()).await;
    assert!(
        matches!(pending, Ok(BackendSnapshotRecovery::InProgress)),
        "{pending:?}"
    );
    let inspected = backend.inspect_snapshot(inspect_request()).await;
    assert!(
        matches!(inspected, Ok(ref value) if value.state == SnapshotState::Creating),
        "{inspected:?}"
    );
    fixture.put_snapshot(snapshot_with_description(
        SNAPSHOT_ID,
        CAPTURE_NAME,
        MACHINE_ID,
        "failed",
        marker,
    ));
    let failed = backend.recover_snapshot_create(snapshot_request()).await;
    assert!(
        matches!(failed, Ok(BackendSnapshotRecovery::Recovered(ref value)) if value == &BackendSnapshot {
            provider_ref: ProviderRef::new(SNAPSHOT_ID), state: SnapshotState::Failed,
        }),
        "{failed:?}"
    );
}

#[tokio::test]
async fn snapshot_inspection_requires_exact_id_name_and_source() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let absent = backend.inspect_snapshot(inspect_request()).await;
    assert!(
        matches!(
            absent,
            Err(Error::NotFound {
                resource: ResourceKind::Snapshot
            })
        ),
        "{absent:?}"
    );
    let marker = Some(SNAPSHOT_OPERATION_MARKER);
    let mut mismatches = Vec::new();
    for (id, name, source, description) in [
        (CAPTURED_SNAPSHOT_ID, CAPTURE_NAME, MACHINE_ID, marker),
        (SNAPSHOT_ID, "different-name", MACHINE_ID, marker),
        (SNAPSHOT_ID, CAPTURE_NAME, OTHER_ID, marker),
        (SNAPSHOT_ID, CAPTURE_NAME, MACHINE_ID, None),
        (
            SNAPSHOT_ID,
            CAPTURE_NAME,
            MACHINE_ID,
            Some(INVALID_SNAPSHOT_OPERATION_MARKER),
        ),
    ] {
        fixture.reply_once(
            "GET",
            SNAPSHOT_PATH,
            Reply::json(
                200,
                snapshot_with_description(id, name, source, "ready", description),
            ),
        );
        let result = backend.inspect_snapshot(inspect_request()).await;
        if !matches!(
            result,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ) {
            mismatches.push(format!("{id} {name} {source} {description:?}: {result:?}"));
        }
    }
    fixture.put_snapshot(snapshot_with_description(
        SNAPSHOT_ID,
        CAPTURE_NAME,
        MACHINE_ID,
        "ready",
        Some(OTHER_SNAPSHOT_OPERATION_MARKER),
    ));
    let result = backend.inspect_snapshot(inspect_request()).await;
    assert!(
        matches!(result, Ok(ref value) if value.provider_ref.as_str() == SNAPSHOT_ID && value.state == SnapshotState::Ready),
        "{result:?}"
    );
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn snapshot_delete_confirms_the_id_and_accepts_absence() {
    let fixture = Fixture::start().await;
    fixture.put_snapshot(snapshot(SNAPSHOT_ID, CAPTURE_NAME, MACHINE_ID, "ready"));
    let backend = fixture.backend();
    for _ in 0..2 {
        let result = backend.delete_snapshot(ProviderRef::new(SNAPSHOT_ID)).await;
        assert!(matches!(result, Ok(())), "{result:?}");
    }
    let calls = fixture.captured();
    assert_eq!(calls.len(), 2);
    for call in &calls {
        assert_eq!(
            (call.method.as_str(), call.path.as_str()),
            ("DELETE", SNAPSHOT_PATH)
        );
        assert_eq!(
            call.headers["x-confirm-delete"],
            "sn_abcdefghijklmnopqrstuvwxyz"
        );
        assert!(
            matches!(call.headers["idempotency-key"].parse::<Uuid>(), Ok(key) if key.get_version_num() == 4)
        );
    }
    assert_ne!(
        calls[0].headers["idempotency-key"],
        calls[1].headers["idempotency-key"]
    );
    assert_eq!(fixture.snapshot_count(), 0);
    assert_eq!(fixture.machine_count(), 1);
}

#[tokio::test]
async fn snapshot_debug_hides_provider_identity_and_failure_text() {
    let fixture = Fixture::start().await;
    let mut saved = snapshot(SNAPSHOT_ID, CAPTURE_NAME, MACHINE_ID, "failed");
    saved["description"] = json!(SNAPSHOT_OPERATION_MARKER);
    saved["error"] = json!("private snapshot failure details");
    fixture.put_snapshot(saved);
    let result = fixture
        .control(Default::default())
        .get_snapshot(SNAPSHOT_ID)
        .await
        .unwrap();
    let debug = format!("{result:?}");
    for private in [
        SNAPSHOT_ID,
        CAPTURE_NAME,
        MACHINE_ID,
        SNAPSHOT_OPERATION_MARKER,
        "private snapshot failure details",
    ] {
        assert!(!debug.contains(private), "{debug}");
    }
}

fn inspect_request() -> BackendInspectSnapshotRequest {
    BackendInspectSnapshotRequest {
        provider_ref: ProviderRef::new(SNAPSHOT_ID),
        source_provider_ref: ProviderRef::new(MACHINE_ID),
        correlation_name: CAPTURE_NAME.to_owned(),
    }
}
