//! Production and injected InstaBox backend construction.

use std::sync::Arc;

use crate::{
    config::InstaboxAdapterConfig,
    control::{api::InstaboxControlApi, client::ReqwestInstaboxControlApi},
    error::Result,
    transport::{http::ReqwestInstaboxHttpTransport, runtime::InstaboxRuntimeTransport},
};

/// InstaBox backend with its validated configuration and control client.
pub struct InstaboxSandboxBackend {
    pub(super) config: InstaboxAdapterConfig,
    pub(super) control: Arc<dyn InstaboxControlApi>,
    pub(crate) runtime: Option<Arc<dyn InstaboxRuntimeTransport>>,
}

impl InstaboxSandboxBackend {
    /// Constructs the production HTTPS client without a provider request.
    pub fn new(config: InstaboxAdapterConfig) -> Result<Self> {
        let transport = Arc::new(ReqwestInstaboxHttpTransport::new(config.clone())?);
        let control = Arc::new(ReqwestInstaboxControlApi::with_transport(transport.clone()));
        Ok(Self::with_runtime_transport(config, control, transport))
    }

    /// Constructs a backend with a supplied control client.
    #[must_use]
    pub fn with_clients(
        config: InstaboxAdapterConfig,
        control: Arc<dyn InstaboxControlApi>,
    ) -> Self {
        Self {
            config,
            control,
            runtime: None,
        }
    }

    /// Constructs a backend over supplied control and runtime clients.
    #[must_use]
    pub fn with_runtime_transport(
        config: InstaboxAdapterConfig,
        control: Arc<dyn InstaboxControlApi>,
        runtime: Arc<dyn InstaboxRuntimeTransport>,
    ) -> Self {
        Self {
            config,
            control,
            runtime: Some(runtime),
        }
    }
}
