//! Configuration, case isolation, and cleanup after every scenario outcome.

use std::{
    collections::BTreeMap,
    env,
    fmt::Display,
    io, panic,
    sync::{Arc, Mutex},
    time::Instant,
};

use futures_util::FutureExt;
use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
    control::{api::InstaboxControlApi, client::ReqwestInstaboxControlApi},
    transport::http::ReqwestInstaboxHttpTransport,
};
use sandbox_interface::ResourceOwner;
use uuid::Uuid;

use super::{sandboxes::SandboxLedger, snapshot::SnapshotCapture, transport::LiveTransport};

/// Logical profile used by the live suite.
pub(super) const PROFILE: &str = "live";
/// Expected provider name of the smallest size.
pub(super) const LIVE_SIZE: &str = "2vcpu-4096mib";
/// Root for workload files and commands.
pub(super) const WORKSPACE: &str = "/workspace";

/// Result with a stage and safe diagnostic text on failure.
pub(super) type LiveResult<T> = Result<T, io::Error>;

/// Adds a stage to an error whose `Display` is safe for test output.
pub(super) trait LiveStage<T> {
    /// Reports only the stage and the error's display text.
    fn stage(self, stage: &'static str) -> LiveResult<T>;
}

impl<T, E: Display> LiveStage<T> for Result<T, E> {
    fn stage(self, stage: &'static str) -> LiveResult<T> {
        self.map_err(|error| io::Error::other(format!("{stage}: {error}")))
    }
}

/// Clients and resources for one live scenario.
pub(super) struct LiveCase {
    /// Adapter with the production transports and redacted diagnostics.
    pub(super) backend: InstaboxSandboxBackend,
    /// Control client for raw machine evidence.
    pub(super) control: Arc<dyn InstaboxControlApi>,
    /// Unique deployment label and snapshot correlation name for this case.
    pub(super) deployment_id: String,
    /// Create requests and confirmed machine identities for cleanup.
    pub(super) sandboxes: Mutex<SandboxLedger>,
    /// Snapshot request and any confirmed identity for cleanup.
    pub(super) snapshot: Option<SnapshotCapture>,
}

impl LiveCase {
    fn new() -> LiveResult<Self> {
        let key = optional_setting("INSTABOX_API_KEY")?
            .ok_or_else(|| io::Error::other("INSTABOX_API_KEY is required"))?;
        let base = optional_setting("INSTABOX_API_BASE")?;
        let template =
            optional_setting("INSTABOX_TEMPLATE")?.unwrap_or_else(|| "agent-browser".to_owned());
        let conventions = InstaboxRuntimeConventions::new(template)
            .and_then(|conventions| conventions.with_idle_timeout_seconds(600))
            .stage("configure live runtime conventions")?;
        let profiles = BTreeMap::from([(
            PROFILE.to_owned(),
            InstaboxProfile {
                size: InstaboxSize::new(2, 4096).stage("configure live size")?,
                allow_public_egress: true,
                denied_destinations: Vec::new(),
            },
        )]);
        let config = InstaboxAdapterConfig::new("instabox-live", key, profiles, conventions)
            .stage("configure live adapter")?;
        let config = match base {
            Some(base) => config
                .with_api_origin(base)
                .stage("configure live API origin")?,
            None => config,
        };
        let transport = Arc::new(LiveTransport(
            ReqwestInstaboxHttpTransport::new(config.clone()).stage("build live HTTPS client")?,
        ));
        let control = Arc::new(ReqwestInstaboxControlApi::with_transport(transport.clone()));
        Ok(Self {
            backend: InstaboxSandboxBackend::with_runtime_transport(
                config,
                control.clone(),
                transport,
            ),
            control,
            deployment_id: format!("instabox-live-{}", Uuid::new_v4().simple()),
            sandboxes: Mutex::default(),
            snapshot: None,
        })
    }
}

/// Reads an optional live setting and reports an encoding error without its value.
fn optional_setting(name: &'static str) -> LiveResult<Option<String>> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => {
            Err(io::Error::other(format!("{name} must be valid UTF-8")))
        }
    }
}

/// Gives a standalone workload scenario a unique agent owner.
pub(super) fn agent_owner() -> ResourceOwner {
    ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4())
}

/// Cleans up even after a scenario panic and preserves the primary failure.
pub(super) async fn run_live(
    name: &'static str,
    scenario: impl AsyncFnOnce(&mut LiveCase) -> LiveResult<()>,
) {
    let mut case = LiveCase::new().unwrap_or_else(|error| panic!("{error}"));
    let started = Instant::now();
    eprintln!("{name}: sandbox.deployment={}", case.deployment_id);
    let result = panic::AssertUnwindSafe(scenario(&mut case))
        .catch_unwind()
        .await;

    let mut cleanup_errors = Vec::new();
    cleanup_errors.extend(case.recover_pending_snapshot().await.err());
    cleanup_errors.extend(case.cleanup_sandboxes().await);
    cleanup_errors.extend(case.cleanup_snapshot().await);
    eprintln!(
        "{name}: {:.2}s including cleanup",
        started.elapsed().as_secs_f64()
    );
    for error in &cleanup_errors {
        eprintln!("{name}: cleanup: {error}");
    }
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{name}: {error}"),
        Err(payload) => panic::resume_unwind(payload),
    }
    if let Some(error) = cleanup_errors.first() {
        panic!("{name}: cleanup failed: {error}");
    }
}
