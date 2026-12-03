//! Snapshot capture and reconciliation by name, source, and operation marker.

use async_trait::async_trait;
use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotCreateOutcome, BackendSnapshotInventory, BackendSnapshotRecovery, Error,
    ProviderRef, ResourceKind, Result, SandboxConsumer, SandboxSnapshots, SnapshotState,
};

use crate::{
    control::snapshots::{Snapshot, SnapshotStatus},
    error::Error as AdapterError,
    transport::identifiers::{valid_machine_id, valid_snapshot_id, valid_snapshot_name},
};

use super::{configured::InstaboxSandboxBackend, identity, mapping};

#[async_trait]
impl SandboxSnapshots for InstaboxSandboxBackend {
    async fn snapshot_inventory(
        &self,
        source_provider_ref: ProviderRef,
        correlation_name: String,
    ) -> Result<BackendSnapshotInventory> {
        let source = source_provider_ref.as_str();
        validate(source, &correlation_name)?;
        let candidates = self.snapshots_by_name(&correlation_name).await?;
        let mut snapshots = Vec::with_capacity(candidates.len());
        for snapshot in candidates {
            if !matches_identity(&snapshot, source) || !snapshot.has_operation_marker() {
                return Err(reconciliation());
            }
            snapshots.push(ProviderRef::new(snapshot.id));
        }
        Ok(BackendSnapshotInventory { snapshots })
    }

    async fn create_snapshot(
        &self,
        request: BackendCreateSnapshotRequest,
    ) -> Result<BackendSnapshotCreateOutcome> {
        let source = request.source_provider_ref.as_str();
        let name = &request.correlation_name;
        validate(source, name)?;
        if !request.before.snapshots.is_empty() {
            return Err(reconciliation());
        }
        let machine = self.read_machine(source).await?;
        if machine
            .metadata
            .get(identity::CONSUMER)
            .and_then(|value| SandboxConsumer::from_metadata(value))
            == Some(SandboxConsumer::Browser)
        {
            return Err(Error::RuntimeConsumerRequired {
                resource: ResourceKind::Snapshot,
                consumer: SandboxConsumer::Browser,
            });
        }
        match self
            .control
            .save_snapshot(source, name, request.operation_id)
            .await
        {
            Ok(snapshot)
                if snapshot.name == *name
                    && matches_identity(&snapshot, source)
                    && snapshot.has_operation_marker_for(request.operation_id) =>
            {
                Ok(match snapshot.status {
                    SnapshotStatus::Pending => BackendSnapshotCreateOutcome::InProgress,
                    SnapshotStatus::Ready | SnapshotStatus::Failed => {
                        BackendSnapshotCreateOutcome::Created(mapped_snapshot(snapshot))
                    }
                })
            }
            Ok(_) | Err(AdapterError::DeliveryAmbiguous) => {
                Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous)
            }
            Err(AdapterError::SnapshotCaptureRefused(refusal)) => {
                Ok(BackendSnapshotCreateOutcome::Refused(refusal))
            }
            Err(error) => mapping::control_result(
                Err(error),
                self.config.backend_id(),
                Some(ResourceKind::Sandbox),
            ),
        }
    }

    async fn recover_snapshot_create(
        &self,
        request: BackendCreateSnapshotRequest,
    ) -> Result<BackendSnapshotRecovery> {
        let source = request.source_provider_ref.as_str();
        validate(source, &request.correlation_name)?;
        if !request.before.snapshots.is_empty() {
            return Ok(BackendSnapshotRecovery::ReconciliationRequired);
        }
        let mut candidates = self.snapshots_by_name(&request.correlation_name).await?;
        let Some(snapshot) = candidates.pop() else {
            return Ok(BackendSnapshotRecovery::InProgress);
        };
        if !candidates.is_empty()
            || !matches_identity(&snapshot, source)
            || !snapshot.has_operation_marker_for(request.operation_id)
        {
            return Ok(BackendSnapshotRecovery::ReconciliationRequired);
        }
        Ok(match snapshot.status {
            SnapshotStatus::Pending => BackendSnapshotRecovery::InProgress,
            SnapshotStatus::Ready | SnapshotStatus::Failed => {
                BackendSnapshotRecovery::Recovered(mapped_snapshot(snapshot))
            }
        })
    }

    async fn inspect_snapshot(
        &self,
        request: BackendInspectSnapshotRequest,
    ) -> Result<BackendSnapshot> {
        let source = request.source_provider_ref.as_str();
        validate(source, &request.correlation_name)?;
        let id = request.provider_ref.as_str();
        if !valid_snapshot_id(id) {
            return Err(invalid_request());
        }
        let snapshot = mapping::control_result(
            self.control.get_snapshot(id).await,
            self.config.backend_id(),
            Some(ResourceKind::Snapshot),
        )?;
        if snapshot.id != id
            || snapshot.name != request.correlation_name
            || !matches_identity(&snapshot, source)
            || !snapshot.has_operation_marker()
        {
            return Err(reconciliation());
        }
        Ok(mapped_snapshot(snapshot))
    }

    async fn delete_snapshot(&self, provider_ref: ProviderRef) -> Result<()> {
        mapping::control_result(
            self.control.delete_snapshot(provider_ref.as_str()).await,
            self.config.backend_id(),
            Some(ResourceKind::Snapshot),
        )
    }
}

impl InstaboxSandboxBackend {
    async fn snapshots_by_name(&self, name: &str) -> Result<Vec<Snapshot>> {
        let snapshots = mapping::control_result(
            self.control.list_snapshots().await,
            self.config.backend_id(),
            Some(ResourceKind::Snapshot),
        )?;
        Ok(snapshots
            .into_iter()
            .filter(|snapshot| snapshot.name == name)
            .collect())
    }
}

fn validate(source: &str, name: &str) -> Result<()> {
    if !valid_machine_id(source) || !valid_snapshot_name(name) {
        return Err(invalid_request());
    }
    Ok(())
}

fn matches_identity(snapshot: &Snapshot, source: &str) -> bool {
    valid_snapshot_id(&snapshot.id) && snapshot.source_machine_id == source
}

fn mapped_snapshot(snapshot: Snapshot) -> BackendSnapshot {
    let state = match snapshot.status {
        SnapshotStatus::Pending => SnapshotState::Creating,
        SnapshotStatus::Ready => SnapshotState::Ready,
        SnapshotStatus::Failed => SnapshotState::Failed,
    };
    BackendSnapshot {
        provider_ref: ProviderRef::new(snapshot.id),
        state,
    }
}

fn reconciliation() -> Error {
    Error::SnapshotReconciliationRequired {
        retained_sandbox: None,
    }
}

fn invalid_request() -> Error {
    Error::internal_with(AdapterError::InvalidRequest, "InstaBox snapshot request")
}
