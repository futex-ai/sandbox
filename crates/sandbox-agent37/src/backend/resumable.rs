//! Bounded sleep and start with exact instance reads.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, Result, SandboxLifetime, SandboxResumableLifecycle,
    SandboxState,
};
use tokio::time::{Instant, timeout};

use crate::{
    control::{
        InstanceStatus::{
            self, Provisioning, Restarting, Running, Sleeping, Starting, Stopped, Stopping,
            Updating, Waking,
        },
        PowerAction::{self, Sleep, Start},
        PowerOutcome,
    },
    error::Error as AdapterError,
    transport::exec::ExecUser,
};

use super::{Agent37SandboxBackend, mapping};

const POWER_TIMEOUT: Duration = Duration::from_secs(300);
const POLL_INTERVAL: Duration = Duration::from_secs(2);
const MAX_WAITS: usize = 150;
const ACTIVITY_TIMEOUT: Duration = Duration::from_secs(60);

#[async_trait]
impl SandboxResumableLifecycle for Agent37SandboxBackend {
    async fn pause_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        self.change_power(provider_ref, PowerAction::Sleep).await
    }

    async fn resume_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        self.change_power(provider_ref, PowerAction::Start).await
    }
}

impl Agent37SandboxBackend {
    async fn change_power(
        &self,
        provider_ref: ProviderRef,
        action: PowerAction,
    ) -> Result<BackendSandbox> {
        match timeout(POWER_TIMEOUT, self.settle_power(provider_ref, action)).await {
            Ok(result) => result,
            Err(_) => Err(self.failure(AdapterError::Unavailable)),
        }
    }

    async fn settle_power(
        &self,
        provider_ref: ProviderRef,
        action: PowerAction,
    ) -> Result<BackendSandbox> {
        let id = self.instance_id(&provider_ref)?;
        let keys = self.metadata_keys();
        let mut waits = 0;
        let mut accepted = false;
        loop {
            let instance = self.result(self.control.inspect(&id).await)?;
            let lifetime = keys.lifetime(instance.metadata.as_ref());
            let resumable = lifetime == Some(SandboxLifetime::IdleAutoPause);
            if !resumable && action == PowerAction::Sleep {
                return Err(self.failure(AdapterError::Unavailable));
            }
            if lifetime.is_none() {
                return Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed,
                });
            }
            let state = self.result(mapping::state(
                &instance,
                lifetime,
                self.clock.as_ref(),
                keys.settings_conflict(&instance)?,
            ))?;
            if !resumable {
                return match state {
                    SandboxState::Ready => Ok(BackendSandbox {
                        provider_ref,
                        state,
                    }),
                    _ => Err(Error::SandboxStateConflict { state }),
                };
            }
            match power_step(action, instance.status, state)? {
                PowerStep::Settled => {
                    if action == PowerAction::Start {
                        self.mark_active(&provider_ref).await?;
                    }
                    return Ok(BackendSandbox {
                        provider_ref,
                        state,
                    });
                }
                _ if waits == MAX_WAITS => return Err(self.failure(AdapterError::Unavailable)),
                PowerStep::Dispatch if !accepted => {
                    let outcome = self.result(self.control.change_power(&id, action).await)?;
                    if outcome == PowerOutcome::Accepted {
                        accepted = true;
                        continue;
                    }
                }
                PowerStep::Dispatch | PowerStep::Poll => {}
            }
            self.pacer.wait(POLL_INTERVAL).await;
            waits += 1;
        }
    }
}

impl Agent37SandboxBackend {
    /// Restarts the idle timer of a running instance with one empty controller exec, because
    /// Agent37 counts only exec calls and instance URL traffic as activity.
    async fn mark_active(&self, provider_ref: &ProviderRef) -> Result<()> {
        let deadline = Instant::now() + ACTIVITY_TIMEOUT;
        let Some(access) = self.running_access(provider_ref, deadline).await? else {
            return Err(self.failure(AdapterError::Unavailable));
        };
        let output = self.result(
            self.exec
                .run(
                    &access.target,
                    "true",
                    ExecUser::Controller,
                    access.deadline,
                )
                .await,
        )?;
        if output.empty_success() {
            Ok(())
        } else {
            Err(self.failure(AdapterError::Unavailable))
        }
    }
}

enum PowerStep {
    Settled,
    Dispatch,
    Poll,
}

fn power_step(
    action: PowerAction,
    status: InstanceStatus,
    state: SandboxState,
) -> Result<PowerStep> {
    if matches!(
        state,
        SandboxState::Failed | SandboxState::Destroying | SandboxState::Destroyed
    ) {
        return Err(Error::SandboxStateConflict { state });
    }
    match (action, status) {
        (Sleep, Sleeping | Stopped) | (Start, Running) => Ok(PowerStep::Settled),
        (Sleep, Running) | (Start, Sleeping | Stopped) => Ok(PowerStep::Dispatch),
        (_, Waking | Stopping) | (Start, Provisioning | Starting | Restarting | Updating) => {
            Ok(PowerStep::Poll)
        }
        _ => Err(Error::SandboxStateConflict { state }),
    }
}
