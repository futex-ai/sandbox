//! Shared Agent37 sandbox fixtures, time controls, and request constructors.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use sandbox_agent37::{
    Agent37AdapterConfig, Agent37Clock, Agent37InstanceType, Agent37Profile, Agent37Region,
    Agent37SandboxBackend, Agent37Shape,
};
use sandbox_interface::{
    BackendCreateSandboxRequest, OperationId, ResourceOwner, SandboxConsumer, SandboxId,
    SandboxLifetime, SandboxNetworkPolicy,
};
use uuid::Uuid;

mod ingress_routes;
mod power;
mod process;
mod runtime_files;
mod runtime_frames;
mod runtime_routes;
mod runtime_state;
mod screen_frames;
mod server;
mod templates;
pub(super) mod terminal_fixture;
mod terminal_routes;
mod terminal_transfers;
mod tls;
mod wire;

pub(super) mod assertions;
pub(super) mod runtime_image;
pub(super) use ingress_routes::{SIGNED_TOKEN, signed_url_reply};
pub(super) use process::{manual_time, manual_time_from_start, run_request, stream_request};
pub(super) use runtime_files::download_reply;
pub(super) use runtime_frames::{Frame, PollStatus, PollStep};
pub(super) use runtime_routes::Action;
pub(super) use runtime_state::Fault;
pub(super) use screen_frames::{ACK, CAPABILITIES, SCREEN_HELPER, screen_output};
pub(super) use server::{FakeServer, instance_for};
pub(super) use terminal_routes::TerminalAction;
pub(super) use wire::{Reply, python_invocation};

pub(super) const API_KEY: &str = "placeholder-private-agent37-key";
pub(super) const BACKEND_ID: &str = "agent37-fixture";
pub(super) const INSTANCE_ID: &str = "box0000001";
pub(super) const CREATED: u64 = 1_800_000_000;
pub(super) const INSTANCES: &str = "/v1/instances";

/// Runs the adapter against the local fake provider.
pub(super) struct Fixture {
    /// Fake control and exec planes.
    pub(super) server: FakeServer,
    /// Adapter configured to use the fake provider.
    pub(super) backend: Agent37SandboxBackend,
    /// Records lifecycle polling delays.
    pub(super) pacer: Arc<power::RecordingPacer>,
    clock: Arc<FixedClock>,
}

impl Fixture {
    /// Starts the fixture with the default configuration and time.
    pub(super) async fn start() -> Self {
        Self::with_config(config(), CREATED).await
    }

    /// Starts the fixture with the supplied configuration and time.
    pub(super) async fn with_config(config: Agent37AdapterConfig, now: u64) -> Self {
        let server = FakeServer::start().await;
        let config = config.with_origins(&server.origin, &server.origin).unwrap();
        let clock = Arc::new(FixedClock(AtomicU64::new(now)));
        let pacer = Arc::new(power::RecordingPacer::default());
        let backend = Agent37SandboxBackend::with_trust_root(config, &server.root_pem)
            .unwrap()
            .with_clock(clock.clone())
            .with_pacer(pacer.clone());
        Self {
            server,
            backend,
            pacer,
            clock,
        }
    }

    /// Sets the current time used to evaluate one-shot deadlines.
    pub(super) fn set_time(&self, now: u64) {
        self.clock.0.store(now, Ordering::Relaxed);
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

struct FixedClock(AtomicU64);

impl Agent37Clock for FixedClock {
    fn unix_seconds(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}
