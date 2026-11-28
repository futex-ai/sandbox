//! Unforced Boat pause with bounded stop and archive confirmation.

use std::time::Duration;

use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, Result, SandboxLifetime, SandboxState,
};
use tokio::time::{sleep, timeout};

use crate::{
    BoatAdapterError,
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
        SandboxState::Paused | SandboxState::Destroying => sandbox.stop.clone(),
        SandboxState::Ready => {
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
    let stop_id = operation.as_ref().and_then(|stop| stop.id.as_deref());
    if stop_id.is_some_and(|id| !valid_stop_id(id)) {
        return Err(mapping::backend_unavailable(backend_id));
    }
    if pause_confirmed(state, stop_id, operation.as_ref(), None)? {
        return Ok(mapping::sandbox(sandbox));
    }

    loop {
        let exact = match stop_id {
            Some(id) => match backend.control.get_stop(provider_ref.as_str(), id).await {
                Err(BoatAdapterError::NotFound) => None,
                result => {
                    let stop =
                        mapping::control_result(result, backend_id, Some(ResourceKind::Sandbox))?;
                    if stop.id.as_deref() != Some(id) {
                        return Err(mapping::backend_unavailable(backend_id));
                    }
                    Some(stop)
                }
            },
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
        if pause_confirmed(state, stop_id, exact.as_ref(), sandbox.stop.as_ref())? {
            return Ok(mapping::sandbox(sandbox));
        }
        sleep(STOP_POLL_INTERVAL).await;
    }
}

/// Requires operation evidence when pause identified a stop before polling.
fn pause_confirmed(
    state: SandboxState,
    stop_id: Option<&str>,
    record: Option<&BoatStopOperation>,
    summary: Option<&BoatStopOperation>,
) -> Result<bool> {
    let mut completed = stop_id.is_none();
    for stop in [record, summary].into_iter().flatten() {
        if stop.forced == Some(true) {
            return Err(Error::SandboxStateConflict {
                state: SandboxState::Failed,
            });
        }
        if stop_id.is_some() && stop.id.as_deref() == stop_id {
            match stop.status {
                BoatStopStatus::Superseded => return Err(Error::SandboxStateConflict { state }),
                BoatStopStatus::Completed if stop.forced == Some(false) => completed = true,
                _ => {}
            }
        }
    }
    Ok(state == SandboxState::Paused && completed)
}
