//! Credentialed test setup and cleanup after every outcome.

use std::{
    collections::BTreeMap, env, fmt::Display, io, panic, sync::Arc, sync::Mutex, time::Instant,
};

use futures_util::FutureExt;
use sandbox_boat::{
    BoatAdapterConfig, BoatProfile, BoatRuntimeConventions, BoatSandboxBackend,
    control::client::ReqwestBoatControlApi,
    runtime::{client::HttpsBoatRuntimeApi, configured::BoatTrustedRuntime},
    transport::http::ReqwestBoatHttpTransport,
};
use uuid::Uuid;

use super::{sandboxes::SandboxResources, snapshot::SnapshotCapture, transport::LiveTransport};

/// Shared sandbox profile. Its only size is `small`.
pub(super) const PROFILE: &str = "live";

/// Errors contain a test stage and safe diagnostic text.
pub(super) type LiveResult<T> = Result<T, io::Error>;

/// Adds an operation name to a redacted error.
pub(super) trait LiveStage<T> {
    /// Adds a stage without printing any response or output payload.
    fn stage(self, stage: &'static str) -> LiveResult<T>;
}

impl<T, E: Display> LiveStage<T> for Result<T, E> {
    fn stage(self, stage: &'static str) -> LiveResult<T> {
        self.map_err(|error| io::Error::other(format!("{stage}: {error}")))
    }
}

/// Clients and resources that belong to one live case.
pub(super) struct LiveCase {
    /// Adapter used for the behaviour under test.
    pub(super) backend: BoatSandboxBackend,
    /// Controller access for checking the startup file without returning its content.
    pub(super) runtime: Arc<HttpsBoatRuntimeApi>,
    /// Exact label value used to prove the case left no sandboxes.
    pub(super) deployment_id: String,
    /// Requests and provider IDs retained until cleanup.
    pub(super) sandboxes: Mutex<SandboxResources>,
    /// The one saved snapshot that the image case can create.
    pub(super) snapshot: Option<SnapshotCapture>,
}

impl LiveCase {
    fn new() -> LiveResult<Self> {
        let key =
            env::var("BOAT_API_KEY").map_err(|_| io::Error::other("BOAT_API_KEY is required"))?;
        let base =
            env::var("BOAT_API_BASE").unwrap_or_else(|_| "https://boat.dev/api/v1".to_owned());
        let conventions = BoatRuntimeConventions::default()
            .with_idle_timeout_seconds(600)
            .stage("live Boat runtime conventions")?;
        let config = BoatAdapterConfig::new(
            "boat-live",
            base,
            key,
            BTreeMap::from([(
                PROFILE.to_owned(),
                BoatProfile {
                    provider_size: "small".to_owned(),
                    allow_public_egress: true,
                    denied_destinations: Vec::new(),
                },
            )]),
        )
        .stage("live Boat configuration")?
        .with_runtime_conventions(conventions);
        let transport = Arc::new(LiveTransport(
            ReqwestBoatHttpTransport::new(config.clone()).stage("live Boat HTTPS client")?,
        ));
        let control = Arc::new(ReqwestBoatControlApi::with_transport(transport.clone()));
        let runtime = Arc::new(HttpsBoatRuntimeApi::new(transport));
        let trusted = Arc::new(BoatTrustedRuntime::new(
            config.clone(),
            control.clone(),
            runtime.clone(),
        ));
        Ok(Self {
            backend: BoatSandboxBackend::with_trusted_runtime(config, control, trusted),
            runtime,
            deployment_id: format!("boat-live-{}", Uuid::new_v4().simple()),
            sandboxes: Mutex::default(),
            snapshot: None,
        })
    }
}

/// Runs the test and reports cleanup failures even when the test also fails.
pub(super) async fn run_live(
    name: &'static str,
    scenario: impl AsyncFnOnce(&mut LiveCase) -> LiveResult<()>,
) {
    let mut case = LiveCase::new().expect("configure live Boat test");
    let started = Instant::now();
    eprintln!("{name}: sandbox.deployment={}", case.deployment_id);
    let result = panic::AssertUnwindSafe(scenario(&mut case))
        .catch_unwind()
        .await;
    let saved_snapshot = case.recover_pending_snapshot().await;
    let sandboxes = case.cleanup_sandboxes().await;
    let snapshot = case.cleanup_snapshot().await;
    eprintln!(
        "{name}: {:.2}s including cleanup",
        started.elapsed().as_secs_f64()
    );

    for error in [&saved_snapshot, &sandboxes, &snapshot]
        .into_iter()
        .filter_map(|result| result.as_ref().err())
    {
        eprintln!("{name}: {error}");
    }
    match result {
        Ok(result) => result.expect(name),
        Err(payload) => panic::resume_unwind(payload),
    }
    saved_snapshot
        .and(sandboxes)
        .and(snapshot)
        .expect("live Boat cleanup");
}
