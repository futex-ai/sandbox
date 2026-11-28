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

/// Reads the exact running sandbox and refreshes a resumable sandbox's deadline.
/// Returns `None` if the caller's absolute budget expires during access.
pub(crate) async fn open(
    control: &dyn BoatControlApi,
    config: &BoatAdapterConfig,
    provider_ref: &ProviderRef,
    deadline: Instant,
    stream_deadline: Option<Duration>,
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
            if Instant::now() >= deadline {
                return Ok(None);
            }
            let idle = config.runtime_conventions().idle_timeout_seconds();
            let ttl_seconds = timeout_seconds(idle, stream_deadline.unwrap_or_default())?;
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

fn timeout_seconds(idle_seconds: u32, stream_deadline: Duration) -> Result<u32> {
    let seconds = stream_deadline
        .as_secs()
        .saturating_add(u64::from(stream_deadline.subsec_nanos() != 0));
    match u32::try_from(seconds.max(u64::from(idle_seconds))) {
        Ok(seconds) => Ok(seconds),
        Err(source) => Err(Error::internal_with(
            source,
            "convert stream deadline to Boat TTL",
        )),
    }
}
