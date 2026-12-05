//! Independent expected snapshot identity and provider fixtures.

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotInventory, ProviderRef, SnapshotId, SnapshotState,
};
use serde_json::{Value, json};

use super::support::{INSTANCE_ID, Reply};

/// Correlation used for the independently calculated digest.
pub(super) const CORRELATION: &str = "private-capture-correlation";
/// Operation of the fixture capture request.
pub(super) const OPERATION: &str = "0190c8e2-0000-7000-8000-000000000001";
/// Exact description for the fixture operation, source, and correlation.
pub(super) const DESCRIPTION: &str = "operation=0190c8e2-0000-7000-8000-000000000001 source=box0000001 correlation=private-capture-correlation";
/// Description of another operation with the fixture source and correlation.
pub(super) const OTHER_OPERATION: &str = "operation=0190c8e2-0000-7000-8000-000000000002 source=box0000001 correlation=private-capture-correlation";
/// Fixture source and correlation in a description that names no operation.
pub(super) const NO_OPERATION: &str = "source=box0000001 correlation=private-capture-correlation";
/// Initial 32 hexadecimal digits of the independently calculated SHA-256.
pub(super) const NAME: &str = "sandbox-snapshot-ea971031795a85b855dca2bcec9029eb";
/// The expected provider reference with its fixed revision pin.
pub(super) const PINNED: &str = "sandbox-snapshot-ea971031795a85b855dca2bcec9029eb@1";
/// A different, well-formed snapshot reference.
pub(super) const OTHER_PIN: &str = "sandbox-snapshot-0123456789abcdef0123456789abcdef@1";
/// Exact unpinned template route for the capture.
pub(super) const TEMPLATE: &str = "/v1/templates/sandbox-snapshot-ea971031795a85b855dca2bcec9029eb";
/// Exact source instance route for the capture.
pub(super) const SOURCE: &str = "/v1/instances/box0000001";
/// Exact snapshot creation route for the capture.
pub(super) const CAPTURE: &str = "/v1/instances/box0000001/snapshot";

/// Builds one fresh capture request for the fixture source.
pub(super) fn capture_request() -> BackendCreateSnapshotRequest {
    BackendCreateSnapshotRequest {
        snapshot_id: SnapshotId::new(),
        operation_id: OPERATION.parse().unwrap(),
        source_provider_ref: ProviderRef::new(INSTANCE_ID),
        correlation_name: CORRELATION.to_owned(),
        before: BackendSnapshotInventory::default(),
    }
}

/// Builds the inspection request matching the fixture capture.
pub(super) fn inspect_request() -> BackendInspectSnapshotRequest {
    BackendInspectSnapshotRequest {
        provider_ref: ProviderRef::new(PINNED),
        source_provider_ref: ProviderRef::new(INSTANCE_ID),
        correlation_name: CORRELATION.to_owned(),
    }
}

/// Builds a workspace template row with the expected capture identity.
pub(super) fn template(status: &str) -> Value {
    json!({
        "name": NAME,
        "scope": "workspace",
        "description": DESCRIPTION,
        "revision": 1,
        "status": status,
        "revisions": [{"revision": 1, "image_digest": "sha256:fixture", "created": 1800000000}]
    })
}

/// Returns a successful template read with one field replaced.
pub(super) fn with_field(field: &str, value: Value) -> Reply {
    let mut row = template("ready");
    row[field] = value;
    Reply::json(200, row)
}

/// Builds the expected shared snapshot at a selected state.
pub(super) fn snapshot(state: SnapshotState) -> BackendSnapshot {
    BackendSnapshot {
        provider_ref: ProviderRef::new(PINNED),
        state,
    }
}
