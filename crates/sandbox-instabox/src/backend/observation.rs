//! Reads suspension evidence before mapping a machine's observed state.

use sandbox_interface::{BackendSandbox, Result, SandboxLifetime, SandboxState};

use crate::control::machine::{Machine, MachineState};

use super::{configured::InstaboxSandboxBackend, identity::MachineLifetime, mapping};

impl InstaboxSandboxBackend {
    /// Reports the provider identity with its observed state.
    pub(super) async fn observed_sandbox(
        &self,
        machine: Machine,
        lifetime: MachineLifetime,
    ) -> Result<BackendSandbox> {
        let state = self.observed_state(&machine, lifetime).await?;
        Ok(mapping::sandbox(machine, state))
    }

    /// Reads suspend history only when a complete one-shot lifetime has evidence.
    pub(super) async fn observed_state(
        &self,
        machine: &Machine,
        lifetime: MachineLifetime,
    ) -> Result<SandboxState> {
        let is_one_shot = matches!(
            lifetime,
            MachineLifetime::Complete(SandboxLifetime::OneShot { .. })
        );
        let wakes_on_use = if is_one_shot
            && matches!(
                machine.state,
                MachineState::Suspending | MachineState::Suspended | MachineState::Resuming
            )
            && mapping::has_lifetime_evidence(machine, lifetime)
        {
            let Ok(operations) = self.control.recent_machine_operations(&machine.id).await else {
                return Err(mapping::backend_unavailable(self.config.backend_id()));
            };
            let trigger = operations
                .iter()
                .rev()
                .find(|operation| operation.kind == "suspend")
                .and_then(|operation| operation.trigger.as_deref());
            matches!(trigger, Some("memory_pressure" | "idle"))
        } else {
            false
        };
        Ok(mapping::sandbox_state(machine, lifetime, wakes_on_use))
    }
}
