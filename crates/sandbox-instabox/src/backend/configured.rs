//! Production and injected InstaBox backend construction.

use std::sync::Arc;

use crate::{
    config::InstaboxAdapterConfig,
    control::{api::InstaboxControlApi, client::ReqwestInstaboxControlApi},
    error::Result,
    transport::http::ReqwestInstaboxHttpTransport,
};

/// InstaBox backend with its validated configuration and control client.
#[expect(
    dead_code,
    reason = "The capability implementations use the stored configuration and client."
)]
pub struct InstaboxSandboxBackend {
    pub(super) config: InstaboxAdapterConfig,
    pub(super) control: Arc<dyn InstaboxControlApi>,
}

impl InstaboxSandboxBackend {
    /// Constructs the production HTTPS client without a provider request.
    pub fn new(config: InstaboxAdapterConfig) -> Result<Self> {
        let transport = Arc::new(ReqwestInstaboxHttpTransport::new(config.clone())?);
        let control = Arc::new(ReqwestInstaboxControlApi::with_transport(transport));
        Ok(Self::with_clients(config, control))
    }

    /// Constructs a backend with a supplied control client.
    #[must_use]
    pub fn with_clients(
        config: InstaboxAdapterConfig,
        control: Arc<dyn InstaboxControlApi>,
    ) -> Self {
        Self { config, control }
    }
}
