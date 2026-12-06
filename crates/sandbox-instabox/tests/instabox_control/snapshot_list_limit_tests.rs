//! Snapshot list reply limits and settings validation.

use sandbox_instabox::{
    InstaboxAdapterError,
    transport::{http::ReqwestInstaboxHttpTransport, settings::InstaboxHttpSettings},
};
use sandbox_interface::{Error, ProviderRef, SandboxSnapshots};
use serde_json::json;

use super::support::{
    fixture::{Fixture, config},
    requests::CAPTURE_NAME,
    snapshots::{
        CAPTURED_SNAPSHOT_ID, SNAPSHOT_LIST_PATH, SNAPSHOT_OPERATION_MARKER, snapshot,
        snapshot_with_description,
    },
    state::{MACHINE_ID, SNAPSHOT_ID},
    wire::Reply,
};

#[test]
fn snapshot_list_response_limit_defaults_to_eight_mib_and_validates_bounds() {
    let defaults = InstaboxHttpSettings::default();
    let mut mismatches = Vec::new();
    for (bytes, allowed) in [(0, false), (1, true), (8_388_608, true), (8_388_609, false)] {
        let settings = InstaboxHttpSettings {
            max_snapshot_list_response_bytes: bytes,
            ..defaults
        };
        let result =
            ReqwestInstaboxHttpTransport::with_settings(config("fixture-key"), settings, None);
        let valid = match &result {
            Ok(_) => allowed,
            Err(InstaboxAdapterError::InvalidRequest) => !allowed,
            Err(_) => false,
        };
        if !valid {
            mismatches.push(format!(
                "limit {bytes} expected allowed={allowed}, got error {:?}",
                result.err()
            ));
        }
    }
    if defaults.max_snapshot_list_response_bytes != 8_388_608 {
        mismatches.push(format!(
            "expected 8 MiB default, got {} bytes",
            defaults.max_snapshot_list_response_bytes
        ));
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn snapshot_inventory_reads_large_lists_up_to_its_own_limit() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    fixture.reply_once("GET", SNAPSHOT_LIST_PATH, large_list(1_048_576));
    let inventory = backend
        .snapshot_inventory(ProviderRef::new(MACHINE_ID), CAPTURE_NAME.to_owned())
        .await;

    fixture.reply_once("GET", SNAPSHOT_LIST_PATH, large_list(8_388_608));
    let oversized = backend
        .snapshot_inventory(ProviderRef::new(MACHINE_ID), CAPTURE_NAME.to_owned())
        .await;
    assert!(
        matches!(oversized, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "list over 8 MiB: {oversized:?}"
    );
    assert!(
        matches!(inventory, Ok(ref value) if value.snapshots == [ProviderRef::new(SNAPSHOT_ID)]),
        "list between 1 MiB and 8 MiB: {inventory:?}"
    );
}

fn large_list(description_bytes: usize) -> Reply {
    let mut unrelated = snapshot(CAPTURED_SNAPSHOT_ID, "other-name", MACHINE_ID, "ready");
    unrelated["description"] = json!("x".repeat(description_bytes));
    let matching = snapshot_with_description(
        SNAPSHOT_ID,
        CAPTURE_NAME,
        MACHINE_ID,
        "ready",
        Some(SNAPSHOT_OPERATION_MARKER),
    );
    Reply::json(200, json!({"snapshots": [unrelated, matching]}))
}
