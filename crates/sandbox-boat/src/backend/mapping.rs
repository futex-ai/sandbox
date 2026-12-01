//! Provider-neutral Boat lifecycle, snapshot, and failure mappings.

use sandbox_interface::{
    BackendSandbox, BackendSnapshot, Error, ProviderRef, ResourceKind, Result, SandboxLifetime,
    SandboxState, SnapshotState,
};

use crate::{
    control::{
        stop::BoatStopStatus,
        types::{BoatSandbox, BoatSandboxState, BoatSavedSnapshot, BoatSavedSnapshotStatus},
    },
    error::{Error as AdapterError, Result as AdapterResult},
};

use super::identity;

pub(super) fn create_result(
    result: AdapterResult<BoatSandbox>,
    backend_id: &str,
) -> Result<BoatSandbox> {
    match result {
        Err(AdapterError::CreateNotSent { source }) => Err(create_not_sent(*source)),
        Err(AdapterError::InvalidRequest) => Err(create_not_sent(AdapterError::InvalidRequest)),
        result => control_result(result, backend_id, Some(ResourceKind::Sandbox)),
    }
}

fn create_not_sent(source: AdapterError) -> Error {
    Error::SandboxCreateNotSent {
        source: Box::new(Error::internal_with(source, "Boat create request")),
    }
}

pub(super) fn control_result<T>(
    result: AdapterResult<T>,
    backend_id: &str,
    resource: Option<ResourceKind>,
) -> Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(AdapterError::NotFound) => Err(Error::NotFound {
            resource: resource.unwrap_or(ResourceKind::Sandbox),
        }),
        Err(AdapterError::StartRefused { refusal }) => Err(Error::SandboxStartRefused {
            backend_id: backend_id.to_owned(),
            refusal,
        }),
        Err(
            AdapterError::Unavailable
            | AdapterError::DeliveryAmbiguous
            | AdapterError::InvalidResponse
            | AdapterError::InvalidPagination
            | AdapterError::ResponseTooLarge,
        ) => Err(backend_unavailable(backend_id)),
        Err(error) => Err(Error::internal_with(error, "Boat control adapter")),
    }
}

/// Maps provider failures that cannot confirm the requested outcome.
pub(super) fn backend_unavailable(backend_id: &str) -> Error {
    Error::BackendUnavailable {
        backend_id: backend_id.to_owned(),
    }
}

pub(super) fn sandbox(value: BoatSandbox) -> BackendSandbox {
    let state = sandbox_state(&value, identity::lifetime(&value.labels));
    BackendSandbox {
        provider_ref: ProviderRef::new(value.id),
        state,
    }
}

pub(super) fn sandbox_state(
    sandbox: &BoatSandbox,
    lifetime: Option<SandboxLifetime>,
) -> SandboxState {
    if matches!(
        (lifetime, sandbox.snapshots),
        (Some(SandboxLifetime::IdleAutoPause), Some(false))
            | (Some(SandboxLifetime::OneShot { .. }), Some(true))
    ) {
        return SandboxState::Failed;
    }

    let stopping = sandbox.stop.as_ref().is_some_and(|stop| {
        matches!(
            stop.status,
            BoatStopStatus::Pending | BoatStopStatus::Failing
        )
    });
    let expired = sandbox.data_expired_at.is_some();
    match sandbox.state {
        BoatSandboxState::Error => SandboxState::Failed,
        BoatSandboxState::Cancelled => SandboxState::Destroyed,
        BoatSandboxState::Archived if stopping => SandboxState::Failed,
        BoatSandboxState::Archived
            if !expired
                && lifetime == Some(SandboxLifetime::IdleAutoPause)
                && sandbox.snapshots == Some(true) =>
        {
            SandboxState::Paused
        }
        BoatSandboxState::Archived => SandboxState::Destroyed,
        _ if expired => SandboxState::Failed,
        _ if stopping => SandboxState::Destroying,
        BoatSandboxState::Archiving => SandboxState::Destroying,
        BoatSandboxState::Init
        | BoatSandboxState::Provisioning
        | BoatSandboxState::Provisioned
        | BoatSandboxState::Cloning => SandboxState::Creating,
        BoatSandboxState::Ready | BoatSandboxState::Idle | BoatSandboxState::Running => {
            SandboxState::Ready
        }
    }
}

pub(super) fn snapshot(value: BoatSavedSnapshot) -> BackendSnapshot {
    let state = match value.status {
        BoatSavedSnapshotStatus::Saving => SnapshotState::Creating,
        BoatSavedSnapshotStatus::Ready => SnapshotState::Ready,
        BoatSavedSnapshotStatus::Failed => SnapshotState::Failed,
    };
    BackendSnapshot {
        provider_ref: ProviderRef::new(value.name),
        state,
    }
}
