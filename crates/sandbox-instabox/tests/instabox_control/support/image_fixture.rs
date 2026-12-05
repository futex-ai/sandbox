//! Platform-owned requests and seeded image sources for TLS tests.

use sandbox_interface::{BackendPrepareImageRequest, ProviderRef, ResourceOwner, SandboxId};
use serde_json::json;
use uuid::Uuid;

use super::{fixture::Fixture, state::MACHINE_ID};

/// Starts a fake with a source that has the capture-enabled lifetime.
pub(crate) async fn start() -> Fixture {
    let fixture = Fixture::start().await;
    let mut machine = fixture.machine(MACHINE_ID);
    machine["metadata"]["sandbox.lifetime"] = json!("idle_auto_pause");
    fixture.put_machine(machine);
    fixture
}

/// Minimal valid request that uses the seeded source.
pub(crate) fn request() -> BackendPrepareImageRequest {
    BackendPrepareImageRequest {
        sandbox_id: SandboxId::new(),
        source_provider_ref: ProviderRef::new(MACHINE_ID),
        owner: ResourceOwner::platform(Uuid::now_v7()),
        input_files: Vec::new(),
        setup_script: "true".to_owned(),
        verify_commands: Vec::new(),
    }
}
