//! Caller-owned capture sources and exact-name recover-only saved snapshots.

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotCreateOutcome, BackendSnapshotInventory, BackendSnapshotRecovery, Error,
    ProviderRef, ResourceKind, Result, SandboxConsumer,
};
use sha2::{Digest, Sha256};

use crate::{
    control::types::{BoatSaveSnapshot, BoatSavedSnapshot, BoatSavedSnapshotStatus},
    error::Error as AdapterError,
    transport::request::valid_sandbox_id,
};

use super::{configured::BoatSandboxBackend, identity, mapping};

pub(super) async fn inventory(
    backend: &BoatSandboxBackend,
    source: ProviderRef,
    correlation_name: String,
) -> Result<BackendSnapshotInventory> {
    validate(&source, &correlation_name)?;
    let prefix = correlation_prefix(&correlation_name);
    let rows = mapping::control_result(
        backend.control.list_snapshots(&prefix).await,
        backend.config.backend_id(),
        Some(ResourceKind::Snapshot),
    )?;
    let snapshots = rows
        .into_iter()
        .filter(|row| {
            row.source_sandbox_id == source.as_str() && matches_correlation(&row.name, &prefix)
        })
        .map(|row| ProviderRef::new(row.name))
        .collect();
    Ok(BackendSnapshotInventory { snapshots })
}

pub(super) async fn create(
    backend: &BoatSandboxBackend,
    request: BackendCreateSnapshotRequest,
) -> Result<BackendSnapshotCreateOutcome> {
    validate(&request.source_provider_ref, &request.correlation_name)?;
    let name = operation_name(&request);
    if !request.before.snapshots.is_empty() || read(backend, &name).await?.is_some() {
        return Err(reconciliation());
    }
    let source = mapping::control_result(
        backend
            .control
            .get_sandbox(request.source_provider_ref.as_str())
            .await,
        backend.config.backend_id(),
        Some(ResourceKind::Sandbox),
    )?;
    if source
        .labels
        .get(identity::CONSUMER)
        .and_then(|value| SandboxConsumer::from_metadata(value))
        == Some(SandboxConsumer::Browser)
    {
        return Err(Error::RuntimeConsumerRequired {
            resource: ResourceKind::Snapshot,
            consumer: SandboxConsumer::Browser,
        });
    }
    if source.snapshots != Some(true) {
        return mapping::control_result(
            Err(AdapterError::SnapshotCaptureDisabled),
            backend.config.backend_id(),
            Some(ResourceKind::Snapshot),
        );
    }
    let result = backend
        .control
        .save_snapshot(BoatSaveSnapshot {
            sandbox_id: request.source_provider_ref.as_str().to_owned(),
            name,
        })
        .await;
    match result {
        Ok(snapshot) => {
            ensure_source(&snapshot, &request.source_provider_ref)?;
            match snapshot.status {
                BoatSavedSnapshotStatus::Saving => Ok(BackendSnapshotCreateOutcome::InProgress),
                BoatSavedSnapshotStatus::Ready | BoatSavedSnapshotStatus::Failed => Ok(
                    BackendSnapshotCreateOutcome::Created(mapping::snapshot(snapshot)),
                ),
            }
        }
        Err(AdapterError::DeliveryAmbiguous) => Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous),
        Err(error) => mapping::control_result(
            Err(error),
            backend.config.backend_id(),
            Some(ResourceKind::Snapshot),
        ),
    }
}

pub(super) async fn recover(
    backend: &BoatSandboxBackend,
    request: BackendCreateSnapshotRequest,
) -> Result<BackendSnapshotRecovery> {
    validate(&request.source_provider_ref, &request.correlation_name)?;
    if !request.before.snapshots.is_empty() {
        return Ok(BackendSnapshotRecovery::ReconciliationRequired);
    }
    let Some(snapshot) = read(backend, &operation_name(&request)).await? else {
        return Ok(BackendSnapshotRecovery::InProgress);
    };
    if snapshot.source_sandbox_id != request.source_provider_ref.as_str() {
        return Ok(BackendSnapshotRecovery::ReconciliationRequired);
    }
    Ok(match snapshot.status {
        BoatSavedSnapshotStatus::Saving => BackendSnapshotRecovery::InProgress,
        BoatSavedSnapshotStatus::Ready | BoatSavedSnapshotStatus::Failed => {
            BackendSnapshotRecovery::Recovered(mapping::snapshot(snapshot))
        }
    })
}

pub(super) async fn inspect(
    backend: &BoatSandboxBackend,
    request: BackendInspectSnapshotRequest,
) -> Result<BackendSnapshot> {
    validate(&request.source_provider_ref, &request.correlation_name)?;
    let name = request.provider_ref.as_str();
    if name != request.correlation_name
        && !matches_correlation(name, &correlation_prefix(&request.correlation_name))
    {
        return Err(reconciliation());
    }
    let snapshot = read(backend, name).await?.ok_or(Error::NotFound {
        resource: ResourceKind::Snapshot,
    })?;
    ensure_source(&snapshot, &request.source_provider_ref)?;
    Ok(mapping::snapshot(snapshot))
}

fn validate(source: &ProviderRef, correlation_name: &str) -> Result<()> {
    if !valid_sandbox_id(source.as_str()) || correlation_name.is_empty() {
        return Err(Error::internal_message(
            "Boat snapshot source or correlation is invalid",
        ));
    }
    Ok(())
}

fn correlation_prefix(correlation_name: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(correlation_name.as_bytes());
    let mut prefix = String::with_capacity(25);
    for &byte in &digest[..12] {
        prefix.push(char::from(HEX[usize::from(byte >> 4)]));
        prefix.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    prefix.push('-');
    prefix
}

fn operation_name(request: &BackendCreateSnapshotRequest) -> String {
    let prefix = correlation_prefix(&request.correlation_name);
    format!("{prefix}{}", request.operation_id.as_uuid().simple())
}

fn matches_correlation(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|operation| {
        operation.len() == 32
            && operation
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

async fn read(backend: &BoatSandboxBackend, name: &str) -> Result<Option<BoatSavedSnapshot>> {
    match backend.control.get_snapshot(name).await {
        Ok(snapshot) => Ok(Some(snapshot)),
        Err(AdapterError::NotFound) => Ok(None),
        Err(error) => mapping::control_result(
            Err(error),
            backend.config.backend_id(),
            Some(ResourceKind::Snapshot),
        ),
    }
}

fn ensure_source(snapshot: &BoatSavedSnapshot, source: &ProviderRef) -> Result<()> {
    if snapshot.source_sandbox_id != source.as_str() {
        return Err(reconciliation());
    }
    Ok(())
}

fn reconciliation() -> Error {
    Error::SnapshotReconciliationRequired {
        retained_sandbox: None,
    }
}
