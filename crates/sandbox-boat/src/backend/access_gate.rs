//! Lifecycle checks before Boat runtime access and resume.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{Error, ProviderRef, ResourceKind, Result, SandboxLifetime, SandboxState};
use tokio::{
    sync::OwnedMutexGuard,
    time::{Instant, timeout_at},
};

use crate::{
    config::BoatAdapterConfig,
    control::{
        api::BoatControlApi,
        types::{BoatSandbox, BoatUpdateSandboxRequest},
    },
};

use super::{
    deadline_reservations::{self, DeadlineReservation},
    identity, mapping,
};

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
    control: &Arc<dyn BoatControlApi>,
    config: &BoatAdapterConfig,
    provider_ref: &ProviderRef,
    deadline: Instant,
    reservation: ReservePolicy,
) -> Result<Option<BoatSandbox>> {
    let access = async {
        if Instant::now() >= deadline {
            return Ok(None);
        }
        let SandboxAccess {
            sandbox,
            reservation: reserved,
            ..
        } = read_for_access(control.as_ref(), config, provider_ref, AccessKind::Runtime).await?;
        let Some(mut reserved) = reserved else {
            return Ok(Some(sandbox));
        };
        let now = Instant::now();
        if now >= deadline {
            return Ok(None);
        }
        let idle = Duration::from_secs(config.runtime_conventions().idle_timeout_seconds().into());
        let requested = reservation.duration(idle, deadline, now);
        let control = control.clone();
        let backend_id = config.backend_id().to_owned();
        let write = tokio::spawn(async move {
            let ttl_seconds = reserved.reserve(&sandbox, requested, &backend_id)?;
            let updated = mapping::control_result(
                control
                    .update_sandbox(&sandbox.id, BoatUpdateSandboxRequest { ttl_seconds })
                    .await,
                &backend_id,
                Some(ResourceKind::Sandbox),
            )?;
            AccessKind::Runtime.check(&updated, Some(SandboxLifetime::IdleAutoPause))?;
            reserved.confirm(&updated);
            Ok(sandbox)
        });
        match write.await {
            Ok(result) => result.map(Some),
            Err(_) => Err(mapping::backend_unavailable(config.backend_id())),
        }
    };
    match timeout_at(deadline, access).await {
        Ok(result) if Instant::now() < deadline => result,
        _ => Ok(None),
    }
}

/// Selects which sandbox states permit access and a deadline write.
#[derive(Clone, Copy)]
pub(super) enum AccessKind {
    /// Requires a running sandbox.
    Runtime,
    /// Also permits a stopped sandbox with a retained disk.
    Resume,
}

impl AccessKind {
    fn check(
        self,
        sandbox: &BoatSandbox,
        lifetime: Option<SandboxLifetime>,
    ) -> Result<SandboxState> {
        let state = match (self, lifetime) {
            (Self::Resume, Some(SandboxLifetime::IdleAutoPause)) => resumable_state(sandbox)?,
            _ => mapping::sandbox_state(sandbox, lifetime),
        };
        match (self, state) {
            (_, SandboxState::Ready) | (Self::Resume, SandboxState::Paused) => Ok(state),
            _ => Err(Error::SandboxStateConflict { state }),
        }
    }
}

/// A checked sandbox and the reservation guard if it needs a write.
pub(super) struct SandboxAccess {
    /// The exact sandbox from the most recent read.
    pub(super) sandbox: BoatSandbox,
    /// The state accepted for this call.
    pub(super) state: SandboxState,
    /// Serializes deadline writes until Boat replies or the transport fails.
    pub(super) reservation: Option<OwnedMutexGuard<DeadlineReservation>>,
}

/// Reads without the lock. A resumable write rechecks state after waiting for
/// the lock or before a stopped resume can clear prior reservations.
pub(super) async fn read_for_access(
    control: &dyn BoatControlApi,
    config: &BoatAdapterConfig,
    provider_ref: &ProviderRef,
    kind: AccessKind,
) -> Result<SandboxAccess> {
    let sandbox = read(control, config, provider_ref).await?;
    let lifetime = identity::lifetime(&sandbox.labels);
    let state = kind.check(&sandbox, lifetime)?;
    if lifetime != Some(SandboxLifetime::IdleAutoPause) {
        return Ok(SandboxAccess {
            sandbox,
            state,
            reservation: None,
        });
    }

    let lock = deadline_reservations::for_sandbox(config, provider_ref);
    let (reserved, waited) = match lock.clone().try_lock_owned() {
        Ok(reserved) => (reserved, false),
        Err(_) => (lock.lock_owned().await, true),
    };
    let (sandbox, lifetime, state) = if waited || state == SandboxState::Paused {
        let sandbox = read(control, config, provider_ref).await?;
        let lifetime = identity::lifetime(&sandbox.labels);
        let state = kind.check(&sandbox, lifetime)?;
        (sandbox, lifetime, state)
    } else {
        (sandbox, lifetime, state)
    };
    Ok(SandboxAccess {
        sandbox,
        state,
        reservation: (lifetime == Some(SandboxLifetime::IdleAutoPause)).then_some(reserved),
    })
}

/// Reads the exact sandbox without extending its deadline.
pub(super) async fn read(
    control: &dyn BoatControlApi,
    config: &BoatAdapterConfig,
    provider_ref: &ProviderRef,
) -> Result<BoatSandbox> {
    let backend_id = config.backend_id();
    let sandbox = mapping::control_result(
        control.get_sandbox(provider_ref.as_str()).await,
        backend_id,
        Some(ResourceKind::Sandbox),
    )?;
    if sandbox.id != provider_ref.as_str() {
        return Err(mapping::backend_unavailable(backend_id));
    }
    Ok(sandbox)
}

/// Requires the documented lifetime and a retained disk before confirming a transition.
pub(super) fn resumable_state(sandbox: &BoatSandbox) -> Result<SandboxState> {
    let lifetime = identity::lifetime(&sandbox.labels);
    if lifetime != Some(SandboxLifetime::IdleAutoPause) || sandbox.snapshots != Some(true) {
        return Err(Error::SandboxStateConflict {
            state: SandboxState::Failed,
        });
    }
    let state = mapping::sandbox_state(sandbox, lifetime);
    if sandbox.data_expired_at.is_some() {
        return Err(Error::SandboxStateConflict { state });
    }
    Ok(state)
}

#[cfg(test)]
#[path = "_tests_/access_gate_tests.rs"]
mod access_gate_tests;
