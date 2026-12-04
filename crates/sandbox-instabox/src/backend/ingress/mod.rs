//! Private port ingress for resumable InstaBox machines.

mod lease;
mod listing;
mod publication;

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendPortIngressRequest, Error, PortIngress, ResourceKind, Result, SandboxPortIngress,
};
use tokio::time::{Instant, timeout_at};
use url::Url;

use crate::error::{Error as AdapterError, Result as AdapterResult};

use super::{access_gate::AccessPolicy, configured::InstaboxSandboxBackend, mapping};

const CALL_BUDGET: Duration = Duration::from_secs(60);

#[async_trait]
impl SandboxPortIngress for InstaboxSandboxBackend {
    async fn port_ingress(&self, request: BackendPortIngressRequest) -> Result<PortIngress> {
        let port = request.port;
        if matches!(port, 0..=1023 | 5901 | 6768) {
            return Err(Error::InvalidPort);
        }
        let deadline = Instant::now() + CALL_BUDGET;
        let mut lease = None;
        let work = async {
            let access = self
                .open_runtime(
                    &request.sandbox_provider_ref,
                    deadline,
                    AccessPolicy::WakeOnUse,
                )
                .await?
                .ok_or_else(|| self.runtime_unavailable())?;
            if !access.lifetime.is_idle_auto_pause() {
                return Err(self.runtime_unavailable());
            }
            let Some(transport) = &self.runtime else {
                return Err(self.runtime_unavailable());
            };
            let domain = self.config.runtime_conventions().routing_domain();
            let target = PortTarget::new(&access.machine, port, domain)
                .ok_or_else(|| self.runtime_unavailable())?;
            lease
                .insert(lease::PortLease::new(
                    self,
                    transport.as_ref(),
                    access,
                    target,
                    deadline,
                ))
                .resolve()
                .await
        };
        let result = match timeout_at(deadline, work).await {
            Ok(result) if Instant::now() < deadline => result,
            _ => Err(self.runtime_unavailable()),
        };
        if result.is_err()
            && let Some(call) = lease
        {
            call.release().await;
        }
        result
    }
}

struct PortTarget {
    port: u16,
    upstream: Url,
}

impl PortTarget {
    fn new(machine: &str, port: u16, domain: &str) -> Option<Self> {
        let suffix = machine.strip_prefix("m_")?;
        let host = format!("{port}-{suffix}.{domain}");
        let upstream = Url::parse(&format!("https://{host}/")).ok()?;
        (host.len() <= 253
            && upstream.scheme() == "https"
            && upstream.host_str() == Some(host.as_str())
            && upstream.port().is_none()
            && upstream.path() == "/"
            && upstream.username().is_empty()
            && upstream.password().is_none()
            && upstream.query().is_none()
            && upstream.fragment().is_none())
        .then_some(Self { port, upstream })
    }

    /// Confirms the written origin before URL parsing can hide an explicit port or path.
    fn confirms(&self, url: &str) -> bool {
        let upstream = self.upstream.as_str();
        upstream.eq_ignore_ascii_case(url)
            || upstream
                .strip_suffix('/')
                .is_some_and(|origin| origin.eq_ignore_ascii_case(url))
    }
}

fn control_result<T>(backend: &InstaboxSandboxBackend, result: AdapterResult<T>) -> Result<T> {
    match result {
        Err(AdapterError::PortRefused) => Err(Error::InvalidPort),
        Ok(_)
        | Err(AdapterError::NotFound | AdapterError::Unauthorized | AdapterError::InvalidRequest) => {
            mapping::control_result(
                result,
                backend.config.backend_id(),
                Some(ResourceKind::Sandbox),
            )
        }
        Err(_) => Err(backend.runtime_unavailable()),
    }
}
