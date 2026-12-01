//! Provider-neutral machine states and adapter error translation.

use sandbox_interface::{
    BackendSandbox, Error, ProviderRef, ResourceKind, Result, SandboxLifetime, SandboxState,
};

use crate::{
    control::machine::{Machine, MachineState},
    error::{Error as AdapterError, Result as AdapterResult},
};

use super::identity;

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

pub(super) fn sandbox(machine: Machine) -> BackendSandbox {
    let state = sandbox_state(&machine, identity::lifetime(&machine.metadata));
    BackendSandbox {
        provider_ref: ProviderRef::new(machine.id),
        state,
    }
}

pub(super) fn sandbox_state(machine: &Machine, lifetime: Option<SandboxLifetime>) -> SandboxState {
    let idle_auto_pause = lifetime == Some(SandboxLifetime::IdleAutoPause);
    match machine.state {
        MachineState::Running if machine.runtime.ready => SandboxState::Ready,
        MachineState::Creating | MachineState::Starting | MachineState::Running => {
            SandboxState::Creating
        }
        MachineState::Suspending | MachineState::Suspended if idle_auto_pause => {
            SandboxState::Paused
        }
        MachineState::Resuming if idle_auto_pause => SandboxState::Creating,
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
