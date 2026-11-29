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

use super::{deadline_reservations, identity, mapping};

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
    fn duration(self, idle: Duration, deadline: Instant, now: Instant) -> Duration {
        let requested = match self {
            Self::Idle => idle,
            Self::Stream(duration) => duration,
            Self::HelperDeadline => deadline.saturating_duration_since(now),
        };
        requested.max(idle)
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
    let id = provider_ref.as_str();
    let backend_id = config.backend_id();
    let access = async {
        let lock = deadline_reservations::for_sandbox(config, provider_ref);
        let mut reserved = lock.lock().await;
        if Instant::now() >= deadline {
            return Ok(None);
        }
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
            let idle =
                Duration::from_secs(config.runtime_conventions().idle_timeout_seconds().into());
            let requested = reservation.duration(idle, deadline, now);
            let ttl_seconds = reserved.reserve(&sandbox, requested, backend_id)?;
            let updated = mapping::control_result(
                control
                    .update_sandbox(id, BoatUpdateSandboxRequest { ttl_seconds })
                    .await,
                backend_id,
                Some(ResourceKind::Sandbox),
            )?;
            require_ready(&updated, lifetime)?;
            reserved.confirm(&updated);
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
