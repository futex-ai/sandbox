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
        types::{BoatSandbox, BoatSandboxState},
    },
    transport::request::valid_stop_id,
};

use super::{access_gate, configured::BoatSandboxBackend, identity, mapping};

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
    let sandbox =
        access_gate::read(backend.control.as_ref(), &backend.config, provider_ref).await?;
    let backend_id = backend.config.backend_id();
    if identity::lifetime(&sandbox.labels) != Some(SandboxLifetime::IdleAutoPause) {
        return Err(mapping::backend_unavailable(backend_id));
    }

    let state = access_gate::resumable_state(&sandbox)?;
    let reply = match state {
        SandboxState::Paused | SandboxState::Destroying => None,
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
            Some(stopped)
        }
        _ => return Err(Error::SandboxStateConflict { state }),
    };
    let (operation, observation) = match &reply {
        Some(reply) => (reply.operation.as_ref(), reply.sandbox.as_ref()),
        None => (None, Some(&sandbox)),
    };
    let mut stop = StopIdentity::default();
    stop.observe(operation, observation, backend_id)?;
    let summary = observation.and_then(|sandbox| sandbox.stop.as_ref());
    if stop.confirmed(state, operation, summary)? {
        return Ok(mapping::sandbox(sandbox));
    }

    loop {
        let exact = match stop.id() {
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
        let sandbox =
            access_gate::read(backend.control.as_ref(), &backend.config, provider_ref).await?;
        let state = access_gate::resumable_state(&sandbox)?;
        if matches!(
            sandbox.state,
            BoatSandboxState::Error | BoatSandboxState::Cancelled
        ) {
            return Err(Error::SandboxStateConflict { state });
        }
        stop.observe(None, Some(&sandbox), backend_id)?;
        if stop.confirmed(state, exact.as_ref(), sandbox.stop.as_ref())? {
            return Ok(mapping::sandbox(sandbox));
        }
        sleep(STOP_POLL_INTERVAL).await;
    }
}

#[derive(Default)]
enum StopIdentity {
    #[default]
    Unidentified,
    Identified(String),
}

impl StopIdentity {
    fn id(&self) -> Option<&str> {
        match self {
            Self::Unidentified => None,
            Self::Identified(id) => Some(id),
        }
    }

    /// Selects the first stop ID that is current for this pause.
    fn observe(
        &mut self,
        operation: Option<&BoatStopOperation>,
        sandbox: Option<&BoatSandbox>,
        backend_id: &str,
    ) -> Result<()> {
        if matches!(self, Self::Identified(_)) {
            return Ok(());
        }
        let id = operation.and_then(|stop| stop.id.as_deref()).or_else(|| {
            let sandbox = sandbox?;
            let stop = sandbox.stop.as_ref()?;
            match (stop.status, sandbox.state) {
                (BoatStopStatus::Pending | BoatStopStatus::Failing, _)
                | (BoatStopStatus::Completed, BoatSandboxState::Archived) => stop.id.as_deref(),
                _ => None,
            }
        });
        if let Some(id) = id {
            if !valid_stop_id(id) {
                return Err(mapping::backend_unavailable(backend_id));
            }
            *self = Self::Identified(id.to_owned());
        }
        Ok(())
    }

    /// Confirms an archive only when the stop evidence belongs to this pause.
    fn confirmed(
        &self,
        state: SandboxState,
        record: Option<&BoatStopOperation>,
        summary: Option<&BoatStopOperation>,
    ) -> Result<bool> {
        let id = self.id();
        let mut completed = id.is_none();
        for stop in [record, summary].into_iter().flatten() {
            let observed = stop.id.as_deref();
            if id.is_some() && observed.is_some() && observed != id {
                return Ok(false);
            }
            let matches_id = id.is_some() && observed == id;
            if stop.status == BoatStopStatus::Superseded && !matches_id {
                continue;
            }
            if stop.forced == Some(true) {
                return Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed,
                });
            }
            if matches_id {
                match stop.status {
                    BoatStopStatus::Superseded => {
                        return Err(Error::SandboxStateConflict { state });
                    }
                    BoatStopStatus::Completed if stop.forced == Some(false) => completed = true,
                    _ => {}
                }
            }
        }
        Ok(state == SandboxState::Paused && completed)
    }
}
