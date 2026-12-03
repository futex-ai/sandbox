//! Wake-on-use evidence from the exact machine's recent operations.

use sandbox_interface::SandboxLifetime;

use crate::control::{
    api::InstaboxControlApi,
    logs::{LoggedOperation, LoggedOperationKind, OperationTrigger},
    machine::{Machine, MachineState},
    operation::OperationState,
};

/// The provider operations that can permit automatic runtime access.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum Wake {
    /// The operation log has no evidence of wake-on-use.
    #[default]
    No,
    /// The provider queued, started, or completed a suspend that wakes on use.
    Suspended,
    /// Machine use already triggered a provider resume.
    Resuming,
}

pub(super) async fn read(
    control: &dyn InstaboxControlApi,
    machine: &Machine,
    lifetime: Option<SandboxLifetime>,
    for_access: bool,
) -> Wake {
    let one_shot = matches!(lifetime, Some(SandboxLifetime::OneShot { .. }));
    match machine.state {
        MachineState::Suspended if for_access || one_shot => (),
        MachineState::Suspending | MachineState::Resuming if one_shot => (),
        _ => return Wake::No,
    }
    let Ok(log) = control.machine_logs(&machine.id).await else {
        return Wake::No;
    };
    let Some(operations) = log.operations.filter(|entries| entries.len() <= 20) else {
        return Wake::No;
    };
    if log.machine_id != machine.id {
        return Wake::No;
    }
    let [earlier @ .., latest] = operations.as_slice() else {
        return Wake::No;
    };
    if machine.state == MachineState::Resuming {
        if latest.machine_id == machine.id
            && latest.kind == LoggedOperationKind::Resume
            && latest.trigger == Some(OperationTrigger::Request)
            && earlier
                .last()
                .is_some_and(|prior| wakes(prior, machine, lifetime))
        {
            return Wake::Resuming;
        }
    } else if wakes(latest, machine, lifetime) {
        return Wake::Suspended;
    }
    Wake::No
}

fn wakes(entry: &LoggedOperation, machine: &Machine, lifetime: Option<SandboxLifetime>) -> bool {
    let valid_state = matches!(
        (machine.state, entry.state),
        (_, OperationState::Succeeded)
            | (
                MachineState::Suspending,
                OperationState::Queued | OperationState::Running
            )
    );
    entry.machine_id == machine.id
        && entry.kind == LoggedOperationKind::Suspend
        && valid_state
        && match entry.trigger {
            Some(OperationTrigger::MemoryPressure) => lifetime.is_some(),
            Some(OperationTrigger::Idle) => lifetime == Some(SandboxLifetime::IdleAutoPause),
            _ => false,
        }
}
