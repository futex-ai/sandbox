//! Explicit suspend and resume with lifetime and readiness checks.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, Result, SandboxResumableLifecycle,
    SandboxState,
};
use tokio::time::{Instant, sleep, timeout_at};

use crate::control::machine::{Machine, MachineState};

use super::{
    configured::InstaboxSandboxBackend,
    identity::{self, MachineLifetime},
    mapping,
};

const PAUSE_BUDGET: Duration = Duration::from_secs(120);
const RESUME_BUDGET: Duration = Duration::from_secs(180);
const MACHINE_POLL_INTERVAL: Duration = Duration::from_secs(1);

#[async_trait]
impl SandboxResumableLifecycle for InstaboxSandboxBackend {
    async fn pause_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        let deadline = deadline(self.config.backend_id(), PAUSE_BUDGET)?;
        match timeout_at(deadline, pause(self, provider_ref.as_str(), deadline)).await {
            Ok(result) => result,
            Err(_) => Err(mapping::backend_unavailable(self.config.backend_id())),
        }
    }

    async fn resume_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        let deadline = deadline(self.config.backend_id(), RESUME_BUDGET)?;
        match timeout_at(deadline, resume(self, provider_ref.as_str(), deadline)).await {
            Ok(result) => result,
            Err(_) => Err(mapping::backend_unavailable(self.config.backend_id())),
        }
    }
}

async fn pause(
    backend: &InstaboxSandboxBackend,
    id: &str,
    deadline: Instant,
) -> Result<BackendSandbox> {
    let (machine, lifetime) = read_until_suspension_settles(backend, id).await?;
    if !lifetime.is_idle_auto_pause() {
        return Err(mapping::backend_unavailable(backend.config.backend_id()));
    }
    let state = backend.observed_state(&machine, lifetime).await?;
    if is_suspended(&machine, lifetime) {
        return Ok(mapping::sandbox(machine, state));
    }
    if state != SandboxState::Ready {
        return Err(Error::SandboxStateConflict { state });
    }
    mapping::control_result(
        backend.control.suspend_machine(id, deadline).await,
        backend.config.backend_id(),
        Some(ResourceKind::Sandbox),
    )?;
    let (observed, lifetime) = read_until_suspension_settles(backend, id).await?;
    let state = backend.observed_state(&observed, lifetime).await?;
    if !is_suspended(&observed, lifetime) {
        return Err(Error::SandboxStateConflict { state });
    }
    Ok(mapping::sandbox(observed, state))
}

async fn resume(
    backend: &InstaboxSandboxBackend,
    id: &str,
    deadline: Instant,
) -> Result<BackendSandbox> {
    let (machine, lifetime) = read_until_suspension_settles(backend, id).await?;
    let state = backend.observed_state(&machine, lifetime).await?;
    if state == SandboxState::Ready {
        return Ok(mapping::sandbox(machine, state));
    }
    if !lifetime.is_idle_auto_pause() {
        return Err(Error::SandboxStateConflict { state });
    }
    let started_resume = match machine.state {
        MachineState::Suspended => {
            mapping::control_result(
                backend.control.resume_machine(id, deadline).await,
                backend.config.backend_id(),
                Some(ResourceKind::Sandbox),
            )?;
            true
        }
        _ if state == SandboxState::Creating => false,
        _ => return Err(Error::SandboxStateConflict { state }),
    };
    read_until_ready(backend, id, started_resume).await
}

fn is_suspended(machine: &Machine, lifetime: MachineLifetime) -> bool {
    machine.state == MachineState::Suspended && lifetime.is_idle_auto_pause()
}

async fn read_until_suspension_settles(
    backend: &InstaboxSandboxBackend,
    id: &str,
) -> Result<(Machine, MachineLifetime)> {
    let is_suspending = |machine: &Machine, lifetime: MachineLifetime| {
        machine.state == MachineState::Suspending && lifetime.is_idle_auto_pause()
    };
    let initial = backend.read_machine(id).await?;
    let lifetime = identity::lifetime(&initial.metadata);
    if !is_suspending(&initial, lifetime) {
        return Ok((initial, lifetime));
    }
    loop {
        let machine = backend.read_machine(id).await?;
        let lifetime = identity::lifetime(&machine.metadata);
        if !is_suspending(&machine, lifetime) {
            return Ok((machine, lifetime));
        }
        sleep(MACHINE_POLL_INTERVAL).await;
    }
}

/// Accepts a still-paused read while a confirmed resume becomes visible.
async fn read_until_ready(
    backend: &InstaboxSandboxBackend,
    id: &str,
    started_resume: bool,
) -> Result<BackendSandbox> {
    loop {
        let machine = backend.read_machine(id).await?;
        let lifetime = identity::lifetime(&machine.metadata);
        let state = backend.observed_state(&machine, lifetime).await?;
        if state == SandboxState::Ready {
            return Ok(mapping::sandbox(machine, state));
        }
        if !lifetime.is_idle_auto_pause()
            || !(state == SandboxState::Creating
                || (started_resume && state == SandboxState::Paused))
        {
            return Err(Error::SandboxStateConflict { state });
        }
        sleep(MACHINE_POLL_INTERVAL).await;
    }
}

fn deadline(backend_id: &str, budget: Duration) -> Result<Instant> {
    Instant::now()
        .checked_add(budget)
        .ok_or_else(|| mapping::backend_unavailable(backend_id))
}

#[cfg(test)]
#[path = "_tests_/resumable_budget_tests.rs"]
mod resumable_budget_tests;
