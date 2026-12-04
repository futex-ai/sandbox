//! Reconciles the persistent token record under one call's publication lease.

use std::time::Duration;

use sandbox_interface::{Error, PortIngress, PortIngressCredential, Result};
use tokio::time::{Instant, sleep};

use crate::{
    backend::access_gate::RuntimeAccess,
    transport::runtime::InstaboxRuntimeTransport,
    trusted_runtime::port_tokens::{ClaimReply, PortTokens, StoreReply, TokenStoreError},
};

use super::{InstaboxSandboxBackend, PortTarget, listing, publication};

const LEASE_DURATION: Duration = Duration::from_secs(30);
const LEASE_POLL_INTERVAL: Duration = Duration::from_secs(1);
const COOKIE_NAME: &str = "__Host-instabox_port_auth";

enum ClaimOutcome {
    Confirmed(String),
    Leased,
    Acquired(Option<String>),
    Retry,
}

pub(super) struct PortLease<'a> {
    backend: &'a InstaboxSandboxBackend,
    tokens: PortTokens<'a>,
    target: PortTarget,
    deadline: Instant,
    may_hold_lease: bool,
}

impl<'a> PortLease<'a> {
    pub(super) fn new(
        backend: &'a InstaboxSandboxBackend,
        runtime: &'a dyn InstaboxRuntimeTransport,
        access: RuntimeAccess,
        target: PortTarget,
        deadline: Instant,
    ) -> Self {
        Self {
            backend,
            tokens: PortTokens::new(runtime, access.machine, access.controller, target.port),
            target,
            deadline,
            may_hold_lease: false,
        }
    }

    pub(super) async fn resolve(&mut self) -> Result<PortIngress> {
        while Instant::now() < self.deadline {
            let entry = listing::checked(self.backend, self.tokens.machine(), &self.target).await?;
            let lease_end = self.deadline.min(Instant::now() + LEASE_DURATION);
            let recorded = match self.claim(listing::private_id(entry.as_ref())).await? {
                ClaimOutcome::Confirmed(token) => return self.ingress(token),
                ClaimOutcome::Leased => {
                    sleep(LEASE_POLL_INTERVAL.min(self.remaining()?)).await;
                    continue;
                }
                ClaimOutcome::Acquired(publication) => publication,
                ClaimOutcome::Retry => continue,
            };
            let fresh = listing::checked(self.backend, self.tokens.machine(), &self.target).await?;
            if let Some(id) = listing::private_id(fresh.as_ref())
                && recorded.as_deref() == Some(id)
            {
                if let ClaimOutcome::Confirmed(token) = self.claim(Some(id)).await? {
                    return self.ingress(token);
                }
                continue;
            }
            let published = publication::publish_or_rotate(
                self.backend,
                self.tokens.machine(),
                &self.target,
                fresh.as_ref(),
                lease_end,
            )
            .await?;
            let stored = self
                .tokens
                .store(&published.publication, &published.token, self.remaining()?)
                .await;
            self.may_hold_lease = stored.is_err();
            match self.helper_result(stored)? {
                StoreReply::Stored {} => return self.ingress(published.token),
                StoreReply::Lost {} => continue,
            }
        }
        Err(self.backend.runtime_unavailable())
    }

    pub(super) async fn release(&self) {
        if self.may_hold_lease {
            self.tokens.release().await;
        }
    }

    async fn claim(&mut self, publication: Option<&str>) -> Result<ClaimOutcome> {
        let remaining = self.remaining()?;
        self.may_hold_lease = true;
        let reply = self.helper_result(self.tokens.claim(publication, remaining).await)?;
        self.may_hold_lease = matches!(reply, ClaimReply::Acquired { .. });
        Ok(match reply {
            ClaimReply::Current { token } => {
                let confirmed =
                    listing::checked(self.backend, self.tokens.machine(), &self.target).await?;
                if publication.is_some() && publication == listing::private_id(confirmed.as_ref()) {
                    ClaimOutcome::Confirmed(token)
                } else {
                    ClaimOutcome::Retry
                }
            }
            ClaimReply::Leased {} => ClaimOutcome::Leased,
            ClaimReply::Acquired { publication } => ClaimOutcome::Acquired(publication),
        })
    }

    fn remaining(&self) -> Result<Duration> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            Err(self.backend.runtime_unavailable())
        } else {
            Ok(remaining)
        }
    }

    fn helper_result<T>(&self, result: std::result::Result<T, TokenStoreError>) -> Result<T> {
        match result {
            Ok(reply) => Ok(reply),
            Err(TokenStoreError::Unavailable) => Err(self.backend.runtime_unavailable()),
            Err(error) => Err(Error::internal_with(error, "InstaBox port token store")),
        }
    }

    fn ingress(&self, token: String) -> Result<PortIngress> {
        let Ok(credential) = PortIngressCredential::cookie(COOKIE_NAME, token) else {
            return Err(self.backend.runtime_unavailable());
        };
        Ok(PortIngress::new(
            self.target.upstream.to_string(),
            Some(credential),
        ))
    }
}
