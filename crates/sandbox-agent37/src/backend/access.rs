//! Identity and lifetime fences before the first exec of a runtime call.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{Error, ProviderRef, Result, SandboxLifetime, SandboxState};
use tokio::time::{Instant, sleep_until, timeout_at};

use crate::{
    control::InstanceStatus,
    error::Error as AdapterError,
    transport::{InstanceId, exec::ExecTarget},
};

use super::{Agent37SandboxBackend, mapping};

pub(super) struct Access {
    pub(super) target: Arc<ExecTarget>,
    pub(super) workspace: String,
    pub(super) deadline: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AccessKind {
    Runtime,
    ReadOnly,
    RunningOnly,
    Image,
}

impl Agent37SandboxBackend {
    pub(super) async fn runtime_access(
        &self,
        provider_ref: &ProviderRef,
        deadline: Instant,
        read_only: bool,
    ) -> Result<Option<Access>> {
        let kind = if read_only {
            AccessKind::ReadOnly
        } else {
            AccessKind::Runtime
        };
        self.access(provider_ref, deadline, kind).await
    }

    /// Reads the instance once and requires it to be running.
    pub(super) async fn running_access(
        &self,
        provider_ref: &ProviderRef,
        deadline: Instant,
    ) -> Result<Option<Access>> {
        self.access(provider_ref, deadline, AccessKind::RunningOnly)
            .await
    }

    pub(super) async fn image_access(
        &self,
        provider_ref: &ProviderRef,
        deadline: Instant,
    ) -> Result<Option<Access>> {
        self.access(provider_ref, deadline, AccessKind::Image).await
    }

    async fn access(
        &self,
        provider_ref: &ProviderRef,
        deadline: Instant,
        kind: AccessKind,
    ) -> Result<Option<Access>> {
        let id = self.instance_id(provider_ref)?;
        if Instant::now() >= deadline {
            return Ok(None);
        }
        let access = self.read_runtime(id, deadline, kind);
        match timeout_at(deadline, access).await {
            Ok(result) if Instant::now() < deadline => result.map(Some),
            _ => Ok(None),
        }
    }

    async fn read_runtime(
        &self,
        id: InstanceId,
        deadline: Instant,
        kind: AccessKind,
    ) -> Result<Access> {
        let keys = self.metadata_keys();
        loop {
            let row = self.result(self.control.inspect(&id).await)?;
            let metadata = row.metadata.as_ref();
            let lifetime = keys.lifetime(metadata);
            let conflict = keys.text(metadata, "settings").is_none()
                || keys.text(metadata, "network") != Some("open")
                || keys.settings_conflict(&row)?;
            let state = self.result(mapping::state(
                &row,
                lifetime,
                self.clock.as_ref(),
                conflict,
            ))?;
            let one_shot = match lifetime {
                Some(SandboxLifetime::OneShot { max_lifetime }) => {
                    let end = row
                        .created
                        .checked_add(max_lifetime.as_secs())
                        .ok_or_else(|| self.failure(AdapterError::Unavailable))?;
                    Some(end)
                }
                Some(SandboxLifetime::IdleAutoPause) => None,
                None => {
                    return Err(Error::SandboxStateConflict {
                        state: SandboxState::Failed,
                    });
                }
            };
            if kind == AccessKind::Image && one_shot.is_some() && state != SandboxState::Destroying
            {
                return Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed,
                });
            }
            let allow_wake = kind == AccessKind::Runtime && one_shot.is_none();
            match (state, row.status) {
                (SandboxState::Ready, InstanceStatus::Running) => {}
                (SandboxState::Paused, InstanceStatus::Sleeping) if allow_wake => {}
                (SandboxState::Paused, InstanceStatus::Waking)
                    if matches!(kind, AccessKind::Runtime | AccessKind::ReadOnly)
                        && one_shot.is_none() =>
                {
                    sleep_until((Instant::now() + Duration::from_millis(250)).min(deadline)).await;
                    continue;
                }
                _ => return Err(Error::SandboxStateConflict { state }),
            }
            let deadline = if let Some(end) = one_shot {
                let now = self.clock.unix_seconds();
                if now >= end {
                    return Err(Error::SandboxStateConflict {
                        state: SandboxState::Destroying,
                    });
                }
                let remaining = Duration::from_secs(end - now);
                deadline.min(Instant::now().checked_add(remaining).unwrap_or(deadline))
            } else {
                deadline
            };
            return Ok(Access {
                target: Arc::new(self.result(self.exec.target(
                    id,
                    self.clock.clone(),
                    one_shot,
                    allow_wake,
                ))?),
                workspace: row.settings.mount_path,
                deadline,
            });
        }
    }
}
