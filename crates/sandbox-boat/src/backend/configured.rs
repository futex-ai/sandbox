//! Boat backend composition over an injected typed control client.

use std::sync::Arc;

use sandbox_interface::Result;

use crate::{
    config::BoatAdapterConfig,
    control::{api::BoatControlApi, client::ReqwestBoatControlApi},
    runtime::{
        api::BoatRuntimeApi,
        client::HttpsBoatRuntimeApi,
        configured::{BoatRuntime, BoatTrustedRuntime, terminals::BoatTerminalRuntime},
    },
    transport::http::ReqwestBoatHttpTransport,
};

use super::mapping;

/// Boat lifecycle, saved-snapshot, and account-capacity implementation.
pub struct BoatSandboxBackend {
    pub(super) config: BoatAdapterConfig,
    pub(super) control: Arc<dyn BoatControlApi>,
    pub(crate) runtime: Arc<dyn BoatRuntime>,
    pub(super) terminal_runtime: Option<Arc<dyn BoatTerminalRuntime>>,
}

impl BoatSandboxBackend {
    /// Constructs the production HTTPS clients without provider calls.
    pub fn new(config: BoatAdapterConfig) -> Result<Self> {
        let transport = mapping::control_result(
            ReqwestBoatHttpTransport::new(config.clone()),
            config.backend_id(),
            None,
        )?;
        let transport = Arc::new(transport);
        let control: Arc<dyn BoatControlApi> =
            Arc::new(ReqwestBoatControlApi::with_transport(transport.clone()));
        let api: Arc<dyn BoatRuntimeApi> = Arc::new(HttpsBoatRuntimeApi::new(transport));
        let runtime = Arc::new(BoatTrustedRuntime::new(
            config.clone(),
            control.clone(),
            api,
        ));
        Ok(Self::with_trusted_runtime(config, control, runtime))
    }

    /// Constructs a backend with injected clients and a terminal-capable trusted runtime.
    #[must_use]
    pub fn with_trusted_runtime(
        config: BoatAdapterConfig,
        control: Arc<dyn BoatControlApi>,
        runtime: Arc<BoatTrustedRuntime>,
    ) -> Self {
        Self {
            config,
            control,
            terminal_runtime: Some(runtime.clone()),
            runtime,
        }
    }

    /// Constructs a backend with explicit control and trusted runtime collaborators.
    #[must_use]
    pub fn with_clients(
        config: BoatAdapterConfig,
        control: Arc<dyn BoatControlApi>,
        runtime: Arc<dyn BoatRuntime>,
    ) -> Self {
        Self {
            config,
            control,
            runtime,
            terminal_runtime: None,
        }
    }
}
