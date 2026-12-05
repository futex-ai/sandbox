//! Exact machine and lifetime checks before the first runtime request.

use sandbox_interface::{Error, ProviderRef, Result, SandboxState};
use tokio::time::{Instant, timeout_at};

use crate::{control::machine::MachineState, trusted_runtime::layout};

use super::{configured::InstaboxSandboxBackend, identity, mapping, wake};

/// Machine identity and validated controller account used by trusted attempts.
pub(crate) struct RuntimeAccess {
    pub(crate) machine: String,
    pub(crate) controller: String,
    /// Lifetime verified by the runtime gate.
    pub(super) lifetime: identity::MachineLifetime,
}

/// Whether runtime access may wake a machine that the provider suspended.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum AccessPolicy {
    /// Use an already ready machine.
    ReadyOnly,
    /// Also use a suspended machine with confirmed wake-on-use evidence.
    WakeOnUse,
}

impl InstaboxSandboxBackend {
    /// Checks runtime availability without changing the machine's lifetime.
    pub(crate) async fn open_runtime(
        &self,
        provider_ref: &ProviderRef,
        deadline: Instant,
        policy: AccessPolicy,
    ) -> Result<Option<RuntimeAccess>> {
        if Instant::now() >= deadline {
            return Ok(None);
        }
        let result = timeout_at(deadline, self.check_runtime(provider_ref.as_str(), policy)).await;
        match result {
            Ok(result) if Instant::now() < deadline => result.map(Some),
            _ => Ok(None),
        }
    }

    async fn check_runtime(&self, id: &str, policy: AccessPolicy) -> Result<RuntimeAccess> {
        let machine = self.read_machine(id).await?;
        let lifetime = identity::lifetime(&machine.metadata);
        let allow_wake = policy == AccessPolicy::WakeOnUse;
        let now = self.clock.now();
        let wake = wake::read(self.control.as_ref(), &machine, lifetime, allow_wake, now).await;
        let state = mapping::sandbox_state_with_wake(&machine, lifetime, wake, now);
        let wakes = allow_wake
            && state == SandboxState::Paused
            && machine.state == MachineState::Suspended
            && wake == wake::Wake::Suspended;
        if state != SandboxState::Ready && !wakes {
            return Err(Error::SandboxStateConflict { state });
        }
        if let Err(source) = layout::layout(&machine.guest_user) {
            return Err(Error::internal_with(source, "InstaBox runtime layout"));
        }
        Ok(RuntimeAccess {
            machine: machine.id,
            controller: machine.guest_user,
            lifetime,
        })
    }

    pub(crate) fn runtime_unavailable(&self) -> Error {
        mapping::backend_unavailable(self.config.backend_id())
    }
}
