//! Composition of the validated Agent37 backend.

use std::{fmt, sync::Arc};

use crate::{
    config::Agent37AdapterConfig,
    control::{ControlApi, ControlClient},
    error::Result,
    transport::{HttpsClient, Plane, exec::ExecClient},
};

mod access;
mod clock;
mod files;
mod identity;
mod image_phase;
mod image_scrub;
mod images;
mod ingress;
mod lifecycle;
pub(crate) mod mapping;
mod pacing;
mod processes;
mod resumable;
mod screens;
mod snapshot_identity;
mod snapshots;
mod terminal_access;
mod terminal_identity;
mod terminal_operations;
mod terminal_output;
mod terminal_record;
mod terminals;
mod validation;

pub use clock::Agent37Clock;
use clock::SystemClock;
pub use pacing::Agent37Pacer;
use pacing::TokioPacer;
pub(crate) use validation::MANAGED_TOKEN_OVERRIDE;

/// Agent37 adapter for lifecycle, resumable lifecycle, saved snapshots, image preparation,
/// processes, files, port ingress, screens, and terminals.
pub struct Agent37SandboxBackend {
    config: Agent37AdapterConfig,
    control: Arc<dyn ControlApi>,
    exec: Arc<ExecClient>,
    clock: Arc<dyn Agent37Clock>,
    pacer: Arc<dyn Agent37Pacer>,
}

impl Agent37SandboxBackend {
    /// Constructs both verified HTTPS clients without sending requests.
    pub fn new(config: Agent37AdapterConfig) -> Result<Self> {
        Self::build(config, None)
    }

    /// Adds a PEM trust root for an HTTPS deployment with a private CA.
    pub fn with_trust_root(config: Agent37AdapterConfig, extra_root_pem: &[u8]) -> Result<Self> {
        Self::build(config, Some(extra_root_pem))
    }

    fn build(config: Agent37AdapterConfig, extra_root_pem: Option<&[u8]>) -> Result<Self> {
        let control: Arc<dyn ControlApi> = Arc::new(ControlClient(HttpsClient::new(
            &config,
            Plane::Control,
            extra_root_pem,
        )?));
        let exec = ExecClient::new(
            HttpsClient::new(&config, Plane::Exec, extra_root_pem)?,
            control.clone(),
        );
        Ok(Self {
            config,
            control,
            exec: Arc::new(exec),
            clock: Arc::new(SystemClock),
            pacer: Arc::new(TokioPacer),
        })
    }

    /// Uses the supplied clock to evaluate one-shot deadlines.
    #[must_use]
    pub fn with_clock(mut self, clock: Arc<dyn Agent37Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Uses the supplied pacer for waits between lifecycle polls.
    #[must_use]
    pub fn with_pacer(mut self, pacer: Arc<dyn Agent37Pacer>) -> Self {
        self.pacer = pacer;
        self
    }

    /// Stable ID for the consumer registry.
    #[must_use]
    pub fn backend_id(&self) -> &str {
        self.config.backend_id()
    }

    /// Returns whether the registry can route this profile to this backend.
    #[must_use]
    pub fn has_profile(&self, name: &str) -> bool {
        self.config.has_profile(name)
    }
}

impl fmt::Debug for Agent37SandboxBackend {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Agent37SandboxBackend")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}
