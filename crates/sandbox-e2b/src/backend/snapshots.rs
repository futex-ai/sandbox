//! E2B one-to-many snapshot lifecycle and at-most-once recovery.

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotCreateOutcome, BackendSnapshotInventory, BackendSnapshotRecovery, Error,
    ProviderRef, ResourceKind, Result,
};
use sha2::{Digest, Sha256};

use crate::{
    control::{ControlSnapshot, SnapshotNameFilter},
    error::Error as AdapterError,
};

use super::{configured::E2bSandboxBackend, mapping};

pub(super) async fn inventory(
    backend: &E2bSandboxBackend,
    source_provider_ref: ProviderRef,
    correlation_name: String,
) -> Result<BackendSnapshotInventory> {
    let prefix = correlation_prefix(backend, &source_provider_ref, &correlation_name)?;
    let snapshots = control_result(
        backend,
        backend
            .control
            .list_snapshots(
                source_provider_ref.as_str(),
                SnapshotNameFilter::CorrelationPrefix(&prefix),
            )
            .await,
    )?;
    Ok(BackendSnapshotInventory {
        snapshots: snapshots
            .into_iter()
            .map(|snapshot| ProviderRef::new(snapshot.snapshot_id))
            .collect(),
    })
}

pub(super) async fn create(
    backend: &E2bSandboxBackend,
    request: BackendCreateSnapshotRequest,
) -> Result<BackendSnapshotCreateOutcome> {
    let name = operation_name(backend, &request)?;
    match backend
        .control
        .create_snapshot(request.source_provider_ref.as_str(), &name)
        .await
    {
        Ok(snapshot) => Ok(complete_snapshot(backend, &request, snapshot).await.map_or(
            BackendSnapshotCreateOutcome::DeliveryAmbiguous,
            BackendSnapshotCreateOutcome::Created,
        )),
        Err(AdapterError::DeliveryAmbiguous) => Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous),
        Err(error) => Err(map_control(backend, error)),
    }
}

pub(super) async fn recover(
    backend: &E2bSandboxBackend,
    request: BackendCreateSnapshotRequest,
) -> Result<BackendSnapshotRecovery> {
    let name = operation_name(backend, &request)?;
    let mut candidates = control_result(
        backend,
        backend
            .control
            .list_snapshots(
                request.source_provider_ref.as_str(),
                SnapshotNameFilter::Exact(&name),
            )
            .await,
    )?
    .into_iter();
    match (candidates.next(), candidates.next()) {
        (None, _) => Ok(BackendSnapshotRecovery::InProgress),
        (Some(candidate), None) => Ok(complete_snapshot(backend, &request, candidate)
            .await
            .map_or(
                BackendSnapshotRecovery::ReconciliationRequired,
                BackendSnapshotRecovery::Recovered,
            )),
        (Some(_), Some(_)) => Ok(BackendSnapshotRecovery::ReconciliationRequired),
    }
}

/// Completes a candidate whose alias already proves the operation's identity.
async fn complete_snapshot(
    backend: &E2bSandboxBackend,
    request: &BackendCreateSnapshotRequest,
    candidate: ControlSnapshot,
) -> Option<BackendSnapshot> {
    let snapshot = mapping::ready_snapshot(candidate.snapshot_id);
    if request.before.snapshots.contains(&snapshot.provider_ref) {
        return None;
    }
    reconnect_source(backend, &request.source_provider_ref).await;
    Some(snapshot)
}

async fn reconnect_source(backend: &E2bSandboxBackend, source_provider_ref: &ProviderRef) {
    if backend
        .control
        .connect_sandbox(source_provider_ref.as_str())
        .await
        .is_err()
    {
        tracing::warn!(
            backend_id = %backend.config.backend_id(),
            "E2B source reconnect after snapshot did not complete"
        );
    }
}

pub(super) async fn inspect(
    backend: &E2bSandboxBackend,
    request: BackendInspectSnapshotRequest,
) -> Result<BackendSnapshot> {
    let prefix = correlation_prefix(
        backend,
        &request.source_provider_ref,
        &request.correlation_name,
    )?;
    let snapshot = control_result(
        backend,
        backend
            .control
            .get_snapshot(
                request.source_provider_ref.as_str(),
                SnapshotNameFilter::Inspection {
                    correlation_prefix: &prefix,
                    legacy_alias: &request.correlation_name,
                },
                request.provider_ref.as_str(),
            )
            .await,
    )?;
    if snapshot.snapshot_id != request.provider_ref.as_str() {
        return Err(Error::internal_message(
            "E2B snapshot inspection response identity mismatch",
        ));
    }
    Ok(mapping::ready_snapshot(snapshot.snapshot_id))
}

pub(super) async fn delete(backend: &E2bSandboxBackend, provider_ref: ProviderRef) -> Result<()> {
    control_result(
        backend,
        backend.control.delete_snapshot(provider_ref.as_str()).await,
    )
}

fn operation_name(
    backend: &E2bSandboxBackend,
    request: &BackendCreateSnapshotRequest,
) -> Result<String> {
    let prefix = correlation_prefix(
        backend,
        &request.source_provider_ref,
        &request.correlation_name,
    )?;
    Ok(format!(
        "{prefix}{}",
        request.operation_id.as_uuid().simple()
    ))
}

fn correlation_prefix(
    backend: &E2bSandboxBackend,
    source: &ProviderRef,
    correlation_name: &str,
) -> Result<String> {
    if source.as_str().is_empty() || correlation_name.is_empty() {
        return Err(map_control(backend, AdapterError::InvalidRequest));
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(correlation_name.as_bytes());
    let mut prefix = String::with_capacity(25);
    for &byte in &digest[..12] {
        prefix.push(char::from(HEX[usize::from(byte >> 4)]));
        prefix.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    prefix.push('-');
    Ok(prefix)
}

fn map_control(backend: &E2bSandboxBackend, error: AdapterError) -> Error {
    mapping::control(
        error,
        backend.config.backend_id(),
        Some(ResourceKind::Snapshot),
    )
}

fn control_result<T>(backend: &E2bSandboxBackend, result: crate::error::Result<T>) -> Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => Err(map_control(backend, error)),
    }
}
