//! Boat stop and resume lifecycle.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, Result, SandboxResumableLifecycle,
    SandboxState,
};
use tokio::time::{Instant, sleep, timeout_at};

use crate::control::types::{BoatResumeRequest, BoatResumeStatus};

use super::{
    access_gate::{self, AccessKind, SandboxAccess},
    configured::BoatSandboxBackend,
    mapping, resumable_stop,
};

const RESUME_TIMEOUT: Duration = Duration::from_secs(120);
const RESUME_POLL_INTERVAL: Duration = Duration::from_secs(1);

#[async_trait]
impl SandboxResumableLifecycle for BoatSandboxBackend {
    async fn pause_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        resumable_stop::pause(self, &provider_ref).await
    }

    async fn resume_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        let deadline = Instant::now() + RESUME_TIMEOUT;
        match timeout_at(deadline, resume(self, &provider_ref, deadline)).await {
            Ok(result) if Instant::now() < deadline => result,
            _ => Err(mapping::backend_unavailable(self.config.backend_id())),
        }
    }
}

async fn resume(
    backend: &BoatSandboxBackend,
    provider_ref: &ProviderRef,
    deadline: Instant,
) -> Result<BackendSandbox> {
    let SandboxAccess {
        sandbox,
        state,
        reservation,
    } = access_gate::read_for_access(
        backend.control.as_ref(),
        &backend.config,
        provider_ref,
        AccessKind::Resume,
    )
    .await?;
    let Some(mut reserved) = reservation else {
        return Ok(mapping::sandbox(sandbox));
    };
    if Instant::now() >= deadline {
        return Err(mapping::backend_unavailable(backend.config.backend_id()));
    }
    let backend_id = backend.config.backend_id().to_owned();
    let idle = backend.config.runtime_conventions().idle_timeout_seconds();
    let control = backend.control.clone();
    let write = tokio::spawn(async move {
        let ttl_seconds = if state == SandboxState::Paused {
            reserved.forget();
            idle
        } else {
            reserved.reserve(&sandbox, Duration::from_secs(idle.into()), &backend_id)?
        };
        let resumed = mapping::control_result(
            control
                .resume_sandbox(
                    &sandbox.id,
                    BoatResumeRequest {
                        no_env: true,
                        ttl_seconds,
                    },
                )
                .await,
            &backend_id,
            Some(ResourceKind::Sandbox),
        )?;
        if let Some(sandbox) = &resumed.sandbox {
            reserved.confirm(sandbox);
        }
        Ok(resumed)
    });
    let resumed = match write.await {
        Ok(result) => result,
        Err(_) => Err(mapping::backend_unavailable(backend.config.backend_id())),
    }?;
    match resumed.status {
        BoatResumeStatus::SandboxStopping => {
            return Err(Error::SandboxStateConflict {
                state: SandboxState::Destroying,
            });
        }
        BoatResumeStatus::SnapshotDataExpired => {
            return Err(Error::SandboxStateConflict {
                state: SandboxState::Destroyed,
            });
        }
        BoatResumeStatus::Running | BoatResumeStatus::Resuming => {}
    }

    loop {
        let sandbox =
            access_gate::read(backend.control.as_ref(), &backend.config, provider_ref).await?;
        let state = access_gate::resumable_state(&sandbox)?;
        match state {
            SandboxState::Ready => return Ok(mapping::sandbox(sandbox)),
            SandboxState::Creating | SandboxState::Paused => sleep(RESUME_POLL_INTERVAL).await,
            _ => return Err(Error::SandboxStateConflict { state }),
        }
    }
}
