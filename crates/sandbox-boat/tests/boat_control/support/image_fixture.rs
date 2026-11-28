//! Image request data and phase replies for the local provider fixture.

use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::{
    BackendPrepareImageRequest, ProviderRef, RealizeImageFileInput, ResourceOwner, SandboxId,
};
use serde_json::{Value, json};

use crate::access_gate_tests::{idle_sandbox, put_sandbox};

use super::{fixture::Fixture, state::CAPTURE_SOURCE};

pub struct PhaseReply {
    pub reported_bytes: usize,
    pub shell_status: i32,
}

impl PhaseReply {
    pub fn streams(&self) -> (Vec<u8>, Vec<u8>) {
        (
            vec![0; self.reported_bytes],
            format!("{}\n", self.shell_status).into_bytes(),
        )
    }
}

pub async fn start(phases: &[(usize, i32)]) -> Fixture {
    start_with_conventions(phases, BoatRuntimeConventions::default()).await
}

pub async fn start_with_conventions(
    phases: &[(usize, i32)],
    conventions: BoatRuntimeConventions,
) -> Fixture {
    let conventions = conventions.with_idle_timeout_seconds(20).unwrap();
    let fixture = Fixture::start_with_conventions(conventions).await;
    put_sandbox(&fixture, source());
    fixture.state.lock().unwrap().runtime.image_phases = phases
        .iter()
        .map(|&(reported_bytes, shell_status)| PhaseReply {
            reported_bytes,
            shell_status,
        })
        .collect();
    fixture
}

pub fn source() -> Value {
    let mut row = idle_sandbox();
    row["holdsCreatorLogins"] = json!(false);
    row
}

pub fn request() -> BackendPrepareImageRequest {
    BackendPrepareImageRequest {
        sandbox_id: SandboxId::new(),
        source_provider_ref: ProviderRef::new(CAPTURE_SOURCE),
        owner: ResourceOwner::platform(SandboxId::new().as_uuid()),
        input_files: Vec::new(),
        setup_script: "printf 'private-setup-data'".to_owned(),
        verify_commands: vec!["test -f private-check-path".to_owned()],
    }
}

pub fn input(path: &str, bytes: &[u8]) -> RealizeImageFileInput {
    RealizeImageFileInput {
        root: "/workspace".to_owned(),
        path: path.to_owned(),
        bytes: bytes.to_vec(),
    }
}

pub fn phase_scripts(manifests: &[Value]) -> Vec<&str> {
    manifests
        .iter()
        .filter(|manifest| manifest["operation"] == "process")
        .map(|manifest| {
            manifest["args"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()
                .as_str()
                .unwrap()
        })
        .collect()
}
