//! Guarded, deadline-bounded port ingress through Agent37 embed links.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendPortIngressRequest, Error, PortIngress, Result, SandboxPortIngress, SandboxState,
};
use tokio::time::{Instant, timeout_at};

use crate::{error::Error as AdapterError, runtime::check_port, transport::InstanceId};

use super::Agent37SandboxBackend;

const CALL_BUDGET: Duration = Duration::from_secs(60);
const MIN_TTL_SECONDS: u64 = 60;
const LIFETIME_ALLOWANCE_SECONDS: u64 = 5;
const TOKEN_LENGTH: usize = 40;

#[async_trait]
impl SandboxPortIngress for Agent37SandboxBackend {
    async fn port_ingress(&self, request: BackendPortIngressRequest) -> Result<PortIngress> {
        let BackendPortIngressRequest {
            sandbox_provider_ref,
            port,
        } = request;
        if matches!(port, 0 | 22022 | 7681) {
            return Err(Error::InvalidPort);
        }

        let deadline = Instant::now() + CALL_BUDGET;
        let unavailable = || self.failure(AdapterError::Unavailable);
        let access = self
            .runtime_access(&sandbox_provider_ref, deadline, false)
            .await?
            .ok_or_else(unavailable)?;
        let one_shot = access.target.one_shot;
        self.ingress_ttl(one_shot)?;

        let conventions = self.config.runtime_conventions();
        let guard = check_port(
            &self.exec,
            &access.target,
            conventions,
            port,
            access.deadline,
        )
        .await;
        if Instant::now() >= deadline {
            return Err(unavailable());
        }
        match guard {
            Err(AdapterError::ForeignPortListener) => return Err(Error::InvalidPort),
            Err(AdapterError::DeadlineExpired | AdapterError::ExecAmbiguous) => {
                return Err(unavailable());
            }
            result => self.result(result)?,
        }

        let id = self.result(InstanceId::try_from(
            sandbox_provider_ref.as_str().to_owned(),
        ))?;
        let ttl = self.ingress_ttl(one_shot)?;
        let mint = self.control.signed_url(&id, port, ttl);
        let reply = match timeout_at(deadline, mint).await {
            Ok(result) if Instant::now() < deadline => self.result(result)?,
            _ => return Err(unavailable()),
        };
        if reply.port != port || one_shot.is_some_and(|end| reply.expires_at > i128::from(end)) {
            return Err(unavailable());
        }

        let upstream = upstream(&id, port, conventions.routing_domain(), &reply.url)
            .ok_or_else(unavailable)?;
        Ok(PortIngress::new(upstream, None))
    }
}

impl Agent37SandboxBackend {
    fn ingress_ttl(&self, one_shot: Option<u64>) -> Result<u64> {
        let configured = u64::from(
            self.config
                .runtime_conventions()
                .ingress_link_lifetime_seconds(),
        );
        let Some(end) = one_shot else {
            return Ok(configured);
        };
        let now = self.clock.unix_seconds();
        if now >= end {
            return Err(Error::SandboxStateConflict {
                state: SandboxState::Destroying,
            });
        }
        let usable = (end - now).saturating_sub(LIFETIME_ALLOWANCE_SECONDS);
        if usable < MIN_TTL_SECONDS {
            return Err(self.failure(AdapterError::Unavailable));
        }
        Ok(configured.min(usable))
    }
}

fn upstream(id: &InstanceId, port: u16, routing_domain: &str, url: &str) -> Option<String> {
    let prefix = format!("https://{}-{port}-", id.as_str());
    let suffix = format!(".{routing_domain}/");
    let token = url.strip_prefix(&prefix)?.strip_suffix(&suffix)?;
    if token.len() != TOKEN_LENGTH
        || !token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    Some(format!("{prefix}{token}{suffix}"))
}
