//! Lifecycle checks before Boat runtime calls.

use std::time::Duration;

use sandbox_interface::{Error, ProviderRef, ResourceKind, Result, SandboxLifetime, SandboxState};
use tokio::time::{Instant, timeout_at};

use crate::{
    config::BoatAdapterConfig,
    control::{
        api::BoatControlApi,
        types::{BoatSandbox, BoatUpdateSandboxRequest},
    },
};

use super::{identity, mapping};

/// Selects the lifetime to reserve when the gate refreshes a running sandbox.
pub(crate) enum ReservePolicy {
    /// Reserves the configured idle timeout.
    Idle,
    /// Reserves at least the full stream duration.
    Stream(Duration),
    /// Reserves at least the time left until the helper's absolute deadline.
    HelperDeadline,
}

impl ReservePolicy {
    fn ttl_seconds(self, idle_seconds: u32, deadline: Instant, now: Instant) -> Result<u32> {
        let duration = match self {
            Self::Idle => return Ok(idle_seconds),
            Self::Stream(duration) => duration,
            Self::HelperDeadline => deadline.saturating_duration_since(now),
        };
        let seconds = duration
            .as_secs()
            .saturating_add(u64::from(duration.subsec_nanos() != 0));
        match u32::try_from(seconds.max(u64::from(idle_seconds))) {
            Ok(seconds) => Ok(seconds),
            Err(source) => Err(Error::internal_with(
                source,
                "convert access reservation to Boat TTL",
            )),
        }
    }
}

/// Reads the exact running sandbox and refreshes a resumable sandbox's deadline.
/// Returns `None` if the caller's absolute budget expires during access.
pub(crate) async fn open(
    control: &dyn BoatControlApi,
    config: &BoatAdapterConfig,
    provider_ref: &ProviderRef,
    deadline: Instant,
    reservation: ReservePolicy,
) -> Result<Option<BoatSandbox>> {
    if Instant::now() >= deadline {
        return Ok(None);
    }

    let id = provider_ref.as_str();
    let backend_id = config.backend_id();
    let access = async {
        let sandbox = mapping::control_result(
            control.get_sandbox(id).await,
            backend_id,
            Some(ResourceKind::Sandbox),
        )?;
        let lifetime = identity::lifetime(&sandbox.labels);
        require_ready(&sandbox, lifetime)?;
        if lifetime == Some(SandboxLifetime::IdleAutoPause) {
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let idle = config.runtime_conventions().idle_timeout_seconds();
            let ttl_seconds = reservation.ttl_seconds(idle, deadline, now)?;
            let updated = mapping::control_result(
                control
                    .update_sandbox(id, BoatUpdateSandboxRequest { ttl_seconds })
                    .await,
                backend_id,
                Some(ResourceKind::Sandbox),
            )?;
            require_ready(&updated, lifetime)?;
        }
        Ok(Some(sandbox))
    };
    match timeout_at(deadline, access).await {
        Ok(result) if Instant::now() < deadline => result,
        _ => Ok(None),
    }
}

fn require_ready(sandbox: &BoatSandbox, lifetime: Option<SandboxLifetime>) -> Result<()> {
    let state = mapping::sandbox_state(sandbox, lifetime);
    if state != SandboxState::Ready {
        return Err(Error::SandboxStateConflict { state });
    }
    Ok(())
}

#[cfg(test)]
#[path = "_tests_/access_gate_tests.rs"]
mod access_gate_tests;
