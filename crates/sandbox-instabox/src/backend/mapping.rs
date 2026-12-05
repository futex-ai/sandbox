//! Provider-neutral machine states and adapter error translation.

use std::time::{Duration, SystemTime};

use chrono::{DateTime, TimeDelta};
use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, Result, SandboxLifetime, SandboxState,
};

use crate::{
    control::machine::{Machine, MachineState},
    error::{Error as AdapterError, Result as AdapterResult},
};

use super::{identity::MachineLifetime, wake::Wake};

const DEADLINE_ALLOWANCE: Duration = Duration::from_secs(60);

pub(super) fn control_result<T>(
    result: AdapterResult<T>,
    backend_id: &str,
    resource: Option<ResourceKind>,
) -> Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(AdapterError::NotFound) => match resource {
            Some(resource) => Err(Error::NotFound { resource }),
            None => Err(backend_unavailable(backend_id)),
        },
        Err(AdapterError::StartRefused { refusal }) => Err(Error::SandboxStartRefused {
            backend_id: backend_id.to_owned(),
            refusal,
        }),
        Err(AdapterError::RestoreFailed) => Err(Error::SandboxStateConflict {
            state: SandboxState::Failed,
        }),
        Err(
            AdapterError::Unavailable
            | AdapterError::DeliveryAmbiguous
            | AdapterError::InvalidResponse
            | AdapterError::InvalidPagination
            | AdapterError::ResponseTooLarge,
        ) => Err(backend_unavailable(backend_id)),
        Err(error) => Err(Error::internal_with(error, "InstaBox control adapter")),
    }
}

pub(super) fn backend_unavailable(backend_id: &str) -> Error {
    Error::BackendUnavailable {
        backend_id: backend_id.to_owned(),
    }
}

pub(super) fn sandbox(machine: Machine, state: SandboxState) -> BackendSandbox {
    BackendSandbox {
        provider_ref: ProviderRef::new(machine.id),
        state,
    }
}

/// Maps a provider state after checking the required lifetime evidence.
///
/// A one-shot machine whose deletion deadline has passed reports `Destroying`
/// until the provider reports it deleted, because provider deletion is due.
pub(super) fn sandbox_state_with_wake(
    machine: &Machine,
    lifetime: MachineLifetime,
    wake: Wake,
    now: SystemTime,
) -> SandboxState {
    if !has_lifetime_evidence(machine, lifetime) {
        return SandboxState::Failed;
    }
    if machine.state != MachineState::Deleted && one_shot_expired(machine, lifetime, now) {
        return SandboxState::Destroying;
    }
    let idle_auto_pause = lifetime.is_idle_auto_pause();
    let one_shot = matches!(
        lifetime,
        MachineLifetime::Complete(SandboxLifetime::OneShot { .. })
    );
    match machine.state {
        MachineState::Running if machine.runtime.ready => SandboxState::Ready,
        MachineState::Creating | MachineState::Starting | MachineState::Running => {
            SandboxState::Creating
        }
        MachineState::Suspending | MachineState::Suspended
            if idle_auto_pause || (one_shot && wake == Wake::Suspended) =>
        {
            SandboxState::Paused
        }
        MachineState::Resuming if idle_auto_pause || (one_shot && wake == Wake::Resuming) => {
            SandboxState::Creating
        }
        MachineState::Stopping | MachineState::Stopped if is_starting(machine) => {
            SandboxState::Creating
        }
        MachineState::Stopping
        | MachineState::Stopped
        | MachineState::Suspending
        | MachineState::Suspended
        | MachineState::Resuming
        | MachineState::Error => SandboxState::Failed,
        MachineState::Deleting => SandboxState::Destroying,
        MachineState::Deleted => SandboxState::Destroyed,
    }
}

/// Whether the provider deletion deadline of a one-shot machine has passed.
pub(super) fn one_shot_expired(
    machine: &Machine,
    lifetime: MachineLifetime,
    now: SystemTime,
) -> bool {
    matches!(
        lifetime,
        MachineLifetime::Complete(SandboxLifetime::OneShot { .. })
    ) && machine
        .delete_at
        .as_deref()
        .and_then(|delete_at| DateTime::parse_from_rfc3339(delete_at).ok())
        .is_some_and(|delete_at| now >= SystemTime::from(delete_at))
}

/// Whether an active provider operation still moves the machine to `running`.
fn is_starting(machine: &Machine) -> bool {
    machine.operation_id.is_some() && machine.desired_state == Some(MachineState::Running)
}

/// Verifies the provider settings required by a recorded one-shot lifetime.
pub(super) fn has_lifetime_evidence(machine: &Machine, lifetime: MachineLifetime) -> bool {
    match lifetime {
        MachineLifetime::Complete(SandboxLifetime::OneShot { max_lifetime }) => {
            machine.auto_suspend_after_seconds == Some(None)
                && machine.max_run_minutes == Some(-1)
                && deadline_within_lifetime(machine, max_lifetime).unwrap_or(false)
        }
        MachineLifetime::IncompleteOneShot => false,
        MachineLifetime::Complete(SandboxLifetime::IdleAutoPause) | MachineLifetime::Unknown => {
            true
        }
    }
}

fn deadline_within_lifetime(machine: &Machine, max_lifetime: Duration) -> Option<bool> {
    let created_at = DateTime::parse_from_rfc3339(machine.created_at.as_deref()?).ok()?;
    let delete_at = DateTime::parse_from_rfc3339(machine.delete_at.as_deref()?).ok()?;
    let allowed = TimeDelta::from_std(max_lifetime.checked_add(DEADLINE_ALLOWANCE)?).ok()?;
    Some(delete_at <= created_at.checked_add_signed(allowed)?)
}
