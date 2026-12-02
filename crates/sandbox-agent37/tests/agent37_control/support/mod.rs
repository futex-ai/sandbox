//! Shared Agent37 sandbox fixtures, clock, and request constructors.

use std::sync::Arc;

use sandbox_agent37::{
    Agent37AdapterConfig, Agent37Clock, Agent37InstanceType, Agent37Profile, Agent37Region,
    Agent37SandboxBackend, Agent37Shape,
};
use sandbox_interface::{
    BackendCreateSandboxRequest, OperationId, ResourceOwner, SandboxConsumer, SandboxId,
    SandboxLifetime, SandboxNetworkPolicy,
};
use uuid::Uuid;

mod power;
mod server;
mod templates;
mod tls;
mod wire;

pub(super) mod assertions;
pub(super) use server::{FakeServer, instance_for};
pub(super) use wire::Reply;

pub(super) const API_KEY: &str = "placeholder-private-agent37-key";
pub(super) const BACKEND_ID: &str = "agent37-fixture";
pub(super) const INSTANCE_ID: &str = "box0000001";
pub(super) const CREATED: u64 = 1_800_000_000;
pub(super) const INSTANCES: &str = "/v1/instances";

pub(super) struct Fixture {
    pub(super) server: FakeServer,
    pub(super) backend: Agent37SandboxBackend,
    pub(super) pacer: Arc<power::RecordingPacer>,
}

impl Fixture {
    pub(super) async fn start() -> Self {
        Self::with_config(config(), CREATED).await
    }

    pub(super) async fn with_config(config: Agent37AdapterConfig, now: u64) -> Self {
        let server = FakeServer::start().await;
        let config = config.with_origins(&server.origin, &server.origin).unwrap();
        let pacer = Arc::new(power::RecordingPacer::default());
        let backend = Agent37SandboxBackend::with_trust_root(config, &server.root_pem)
            .unwrap()
            .with_clock(Arc::new(FixedClock(now)))
            .with_pacer(pacer.clone());
        Self {
            server,
            backend,
            pacer,
        }
    }
}

pub(super) fn config() -> Agent37AdapterConfig {
    let general = Agent37Profile::new(
        "workspace-shell",
        Agent37InstanceType::Default,
        Agent37Region::Us,
        Agent37Shape::TwoByFour,
        4,
    )
    .unwrap();
    let vm = Agent37Profile::new(
        "workspace-shell@2",
        Agent37InstanceType::Vm,
        Agent37Region::Eu,
        Agent37Shape::FourByEight,
        90,
    )
    .unwrap()
    .with_mount_path("/private-mount")
    .unwrap();
    Agent37AdapterConfig::new(
        BACKEND_ID,
        API_KEY,
        [
            ("general".to_owned(), general),
            ("virtual-machine".to_owned(), vm),
        ]
        .into(),
    )
    .unwrap()
}

pub(super) fn create_request(lifetime: SandboxLifetime) -> BackendCreateSandboxRequest {
    BackendCreateSandboxRequest {
        sandbox_id: SandboxId::from_uuid(uuid("0194d447-b1d0-7be5-aaf4-000000000001")),
        operation_id: OperationId::from_uuid(uuid("0194d447-b1d0-7be5-aaf4-000000000002")),
        owner: ResourceOwner::agent(
            uuid("0194d447-b1d0-7be5-aaf4-000000000003"),
            uuid("0194d447-b1d0-7be5-aaf4-000000000004"),
        ),
        consumer: SandboxConsumer::Runtime,
        lifetime,
        size: None,
        deployment_id: "deployment-fixture".to_owned(),
        profile: "general".to_owned(),
        network: SandboxNetworkPolicy::Open,
        snapshot_provider_ref: None,
    }
}

fn uuid(value: &str) -> Uuid {
    value.parse().unwrap()
}

struct FixedClock(u64);

impl Agent37Clock for FixedClock {
    fn unix_seconds(&self) -> u64 {
        self.0
    }
}
