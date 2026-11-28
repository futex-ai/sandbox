//! Unforced Boat pause with bounded stop and archive confirmation.

use std::time::Duration;

use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, Result, SandboxLifetime, SandboxState,
};
use tokio::time::{sleep, timeout};

use crate::{
    control::{
        stop::{BoatStopOperation, BoatStopRequest, BoatStopStatus},
        types::BoatSandboxState,
    },
    transport::request::valid_stop_id,
};

use super::{configured::BoatSandboxBackend, identity, mapping, resumable};

const STOP_TIMEOUT: Duration = Duration::from_secs(60);
const STOP_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Stops a resumable sandbox after checking that Boat can preserve its disk.
pub(super) async fn pause(
    backend: &BoatSandboxBackend,
    provider_ref: &ProviderRef,
) -> Result<BackendSandbox> {
    match timeout(STOP_TIMEOUT, stop_and_wait(backend, provider_ref)).await {
        Ok(result) => result,
        Err(_) => Err(mapping::backend_unavailable(backend.config.backend_id())),
    }
}

async fn stop_and_wait(
    backend: &BoatSandboxBackend,
    provider_ref: &ProviderRef,
) -> Result<BackendSandbox> {
    let sandbox = resumable::read(backend, provider_ref).await?;
    let backend_id = backend.config.backend_id();
    if identity::lifetime(&sandbox.labels) != Some(SandboxLifetime::IdleAutoPause) {
        return Err(mapping::backend_unavailable(backend_id));
    }

    let state = resumable::resumable_state(&sandbox)?;
    let operation = match state {
        SandboxState::Paused
            if sandbox
                .stop
                .as_ref()
                .is_some_and(|stop| stop.status == BoatStopStatus::Completed) =>
        {
            check_stop(sandbox.stop.as_ref(), state)?;
            return Ok(mapping::sandbox(sandbox));
        }
        SandboxState::Destroying => sandbox.stop,
        SandboxState::Ready | SandboxState::Paused => {
            let stopped = mapping::control_result(
                backend
                    .control
                    .stop_sandbox(provider_ref.as_str(), BoatStopRequest {})
                    .await,
                backend_id,
                Some(ResourceKind::Sandbox),
            )?;
            if stopped.forced == Some(true) {
                return Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed,
                });
            }
            stopped
                .operation
                .or_else(|| stopped.sandbox.and_then(|sandbox| sandbox.stop))
        }
        _ => return Err(Error::SandboxStateConflict { state }),
    };
    check_stop(operation.as_ref(), state)?;
    let stop_id = operation.as_ref().and_then(|stop| stop.id.as_deref());
    if stop_id.is_some_and(|id| !valid_stop_id(id)) {
        return Err(mapping::backend_unavailable(backend_id));
    }

    loop {
        let exact = match stop_id {
            Some(id) => {
                let stop = mapping::control_result(
                    backend.control.get_stop(provider_ref.as_str(), id).await,
                    backend_id,
                    Some(ResourceKind::Sandbox),
                )?;
                if stop.id.as_deref() != Some(id) {
                    return Err(mapping::backend_unavailable(backend_id));
                }
                Some(stop)
            }
            None => None,
        };
        let sandbox = resumable::read(backend, provider_ref).await?;
        let state = resumable::resumable_state(&sandbox)?;
        if matches!(
            sandbox.state,
            BoatSandboxState::Error | BoatSandboxState::Cancelled
        ) {
            return Err(Error::SandboxStateConflict { state });
        }
        let latest = sandbox.stop.as_ref();
        if let Some(expected) = stop_id
            && let Some(observed) = latest.and_then(|stop| stop.id.as_deref())
            && observed != expected
        {
            return Err(mapping::backend_unavailable(backend_id));
        }
        check_stop(exact.as_ref(), state)?;
        check_stop(latest, state)?;
        let confirmed = exact.as_ref().or(latest);
        if state == SandboxState::Paused
            && confirmed.is_some_and(|stop| stop.status == BoatStopStatus::Completed)
        {
            return Ok(mapping::sandbox(sandbox));
        }
        sleep(STOP_POLL_INTERVAL).await;
    }
}

fn check_stop(operation: Option<&BoatStopOperation>, state: SandboxState) -> Result<()> {
    match operation {
        Some(stop) if stop.forced == Some(true) => Err(Error::SandboxStateConflict {
            state: SandboxState::Failed,
        }),
        Some(stop) if stop.status == BoatStopStatus::Superseded => {
            Err(Error::SandboxStateConflict { state })
        }
        _ => Ok(()),
    }
}
