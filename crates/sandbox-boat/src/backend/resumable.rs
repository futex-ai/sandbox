//! Boat stop and resume lifecycle.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, Result, SandboxLifetime,
    SandboxResumableLifecycle, SandboxState,
};
use tokio::time::{sleep, timeout};

use crate::control::types::{BoatResumeRequest, BoatResumeStatus, BoatSandbox};

use super::{
    configured::BoatSandboxBackend, deadline_reservations, identity, mapping, resumable_stop,
};

const RESUME_TIMEOUT: Duration = Duration::from_secs(120);
const RESUME_POLL_INTERVAL: Duration = Duration::from_secs(1);

#[async_trait]
impl SandboxResumableLifecycle for BoatSandboxBackend {
    async fn pause_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        resumable_stop::pause(self, &provider_ref).await
    }

    async fn resume_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        match timeout(RESUME_TIMEOUT, resume(self, &provider_ref)).await {
            Ok(result) => result,
            Err(_) => Err(mapping::backend_unavailable(self.config.backend_id())),
        }
    }
}

async fn resume(
    backend: &BoatSandboxBackend,
    provider_ref: &ProviderRef,
) -> Result<BackendSandbox> {
    let resumed = {
        let lock = deadline_reservations::for_sandbox(&backend.config, provider_ref);
        let mut reserved = lock.lock().await;
        let sandbox = read(backend, provider_ref).await?;
        let lifetime = identity::lifetime(&sandbox.labels);
        if lifetime != Some(SandboxLifetime::IdleAutoPause) {
            let state = mapping::sandbox_state(&sandbox, lifetime);
            return if state == SandboxState::Ready {
                Ok(mapping::sandbox(sandbox))
            } else {
                Err(Error::SandboxStateConflict { state })
            };
        }

        let backend_id = backend.config.backend_id();
        let idle = backend.config.runtime_conventions().idle_timeout_seconds();
        let ttl_seconds = match resumable_state(&sandbox)? {
            SandboxState::Ready => {
                reserved.reserve(&sandbox, Duration::from_secs(idle.into()), backend_id)?
            }
            SandboxState::Paused => {
                reserved.forget();
                idle
            }
            state => return Err(Error::SandboxStateConflict { state }),
        };
        let resumed = mapping::control_result(
            backend
                .control
                .resume_sandbox(
                    provider_ref.as_str(),
                    BoatResumeRequest {
                        no_env: true,
                        ttl_seconds,
                    },
                )
                .await,
            backend_id,
            Some(ResourceKind::Sandbox),
        )?;
        if let Some(sandbox) = &resumed.sandbox {
            reserved.confirm(sandbox);
        }
        resumed
    };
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
        let sandbox = read(backend, provider_ref).await?;
        let state = resumable_state(&sandbox)?;
        match state {
            SandboxState::Ready => return Ok(mapping::sandbox(sandbox)),
            SandboxState::Creating | SandboxState::Paused => sleep(RESUME_POLL_INTERVAL).await,
            _ => return Err(Error::SandboxStateConflict { state }),
        }
    }
}

/// Reads the exact sandbox without extending its deadline.
pub(super) async fn read(
    backend: &BoatSandboxBackend,
    provider_ref: &ProviderRef,
) -> Result<BoatSandbox> {
    let backend_id = backend.config.backend_id();
    let sandbox = mapping::control_result(
        backend.control.get_sandbox(provider_ref.as_str()).await,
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
