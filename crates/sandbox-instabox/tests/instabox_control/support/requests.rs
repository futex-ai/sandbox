//! Stable create request identities shared by lifecycle tests.

use sandbox_interface::{
    BackendCreateSandboxRequest, BackendCreateSnapshotRequest, BackendSnapshotInventory,
    ProviderRef, ResourceOwner, SandboxConsumer, SandboxLifetime, SandboxNetworkPolicy,
};

use super::state::MACHINE_ID;

pub(crate) const OPERATION_KEY: &str = "019b0000-0000-7000-8000-000000000004";
pub(crate) const CREATED_ID: &str = "m_aaaaaaaaaaaaaaaaaaaaaaaaab";
pub(crate) const OTHER_ID: &str = "m_aaaaaaaaaaaaaaaaaaaaaaaaac";
pub(crate) const CREATE_NAME_PATH: &str =
    "/v1/machines/sandbox-019b0000-0000-7000-8000-000000000004";
pub(crate) const RECOVERY_LIST_PATH: &str =
    "/v1/machines?limit=100&metadata=sandbox.operation%3A019b0000-0000-7000-8000-000000000004";
pub(crate) const CAPTURE_NAME: &str = "Capture.fixture_v1";
pub(crate) const SNAPSHOT_OPERATION_KEY: &str = "019b0000-0000-7000-8000-000000000007";

/// Supplies one valid template create with a fixed owner and operation.
pub(crate) fn create_request() -> BackendCreateSandboxRequest {
    BackendCreateSandboxRequest {
        sandbox_id: "019b0000-0000-7000-8000-000000000003".parse().unwrap(),
        operation_id: OPERATION_KEY.parse().unwrap(),
        owner: ResourceOwner::agent(
            "019b0000-0000-7000-8000-000000000001".parse().unwrap(),
            "019b0000-0000-7000-8000-000000000002".parse().unwrap(),
        ),
        consumer: SandboxConsumer::Runtime,
        lifetime: SandboxLifetime::IdleAutoPause,
        size: None,
        deployment_id: "fixture-deployment".to_owned(),
        profile: "general".to_owned(),
        network: SandboxNetworkPolicy::Open,
        snapshot_provider_ref: None,
    }
}

/// Supplies a snapshot create with a fixed operation and caller-owned source.
pub(crate) fn snapshot_request() -> BackendCreateSnapshotRequest {
    BackendCreateSnapshotRequest {
        snapshot_id: "019b0000-0000-7000-8000-000000000006".parse().unwrap(),
        operation_id: SNAPSHOT_OPERATION_KEY.parse().unwrap(),
        source_provider_ref: ProviderRef::new(MACHINE_ID),
        correlation_name: CAPTURE_NAME.to_owned(),
        before: BackendSnapshotInventory::default(),
    }
}
