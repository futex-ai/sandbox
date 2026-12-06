//! One-dispatch snapshots with recover-only template reconciliation.

use async_trait::async_trait;
use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotCreateOutcome, BackendSnapshotInventory, BackendSnapshotRecovery, Error,
    ProviderRef, ResourceKind, Result, SandboxConsumer, SandboxSnapshots, SnapshotState,
};

use crate::{
    control::{DeleteTarget, InstanceStatus},
    error::Error as AdapterError,
    snapshot_name::SnapshotName,
    transport::InstanceId,
};

use super::{
    Agent37SandboxBackend,
    mapping::{self, FailureReason, InstanceState},
};

#[async_trait]
impl SandboxSnapshots for Agent37SandboxBackend {
    async fn snapshot_inventory(
        &self,
        source_provider_ref: ProviderRef,
        correlation_name: String,
    ) -> Result<BackendSnapshotInventory> {
        let identity = self.snapshot_identity(&source_provider_ref, &correlation_name)?;
        let template = self.result(self.control.read_template(&identity.name).await)?;
        let snapshots = match template {
            Some(template) if identity.matches(&template) => vec![identity.name.provider_ref()],
            _ => Vec::new(),
        };
        Ok(BackendSnapshotInventory { snapshots })
    }

    async fn create_snapshot(
        &self,
        request: BackendCreateSnapshotRequest,
    ) -> Result<BackendSnapshotCreateOutcome> {
        let identity = self.capture_identity(&request)?;
        if !request.before.snapshots.is_empty() {
            return Err(reconciliation_required());
        }
        if self
            .result(self.control.read_template(&identity.name).await)?
            .is_some()
        {
            return Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous);
        }
        self.check_capture_source(&identity.source).await?;
        let description = identity.description(request.operation_id);
        let result = self
            .control
            .capture_snapshot(&identity.source, &identity.name, &description)
            .await;
        Ok(match result {
            Ok(template) => match identity.captured(&template) {
                Some(snapshot) => BackendSnapshotCreateOutcome::Created(snapshot),
                None => BackendSnapshotCreateOutcome::DeliveryAmbiguous,
            },
            Err(AdapterError::CaptureRefused { refusal }) => {
                BackendSnapshotCreateOutcome::Refused(refusal)
            }
            Err(_) => BackendSnapshotCreateOutcome::DeliveryAmbiguous,
        })
    }

    async fn recover_snapshot_create(
        &self,
        request: BackendCreateSnapshotRequest,
    ) -> Result<BackendSnapshotRecovery> {
        let identity = self.capture_identity(&request)?;
        if !request.before.snapshots.is_empty() {
            return Ok(BackendSnapshotRecovery::ReconciliationRequired);
        }
        let Some(template) = self.result(self.control.read_template(&identity.name).await)? else {
            return Ok(BackendSnapshotRecovery::InProgress);
        };
        Ok(match identity.observed(&template) {
            Some(snapshot) if snapshot.state == SnapshotState::Creating => {
                BackendSnapshotRecovery::InProgress
            }
            Some(snapshot) => BackendSnapshotRecovery::Recovered(snapshot),
            None => BackendSnapshotRecovery::ReconciliationRequired,
        })
    }

    async fn inspect_snapshot(
        &self,
        request: BackendInspectSnapshotRequest,
    ) -> Result<BackendSnapshot> {
        let identity =
            self.snapshot_identity(&request.source_provider_ref, &request.correlation_name)?;
        if request.provider_ref != identity.name.provider_ref() {
            return Err(reconciliation_required());
        }
        let template = self
            .result(self.control.read_template(&identity.name).await)?
            .ok_or(Error::NotFound {
                resource: ResourceKind::Snapshot,
            })?;
        identity
            .observed(&template)
            .ok_or_else(reconciliation_required)
    }

    async fn delete_snapshot(&self, provider_ref: ProviderRef) -> Result<()> {
        let name = self.result(SnapshotName::from_ref(&self.config, &provider_ref))?;
        let Some(template) = self.result(self.control.read_template(&name).await)? else {
            return Ok(());
        };
        if !self.proves_snapshot_identity(&name, &template) {
            return Err(reconciliation_required());
        }
        self.result(self.control.delete(DeleteTarget::Template(&name)).await)
    }
}

impl Agent37SandboxBackend {
    async fn check_capture_source(&self, source: &InstanceId) -> Result<()> {
        let instance = self.result(self.control.inspect(source).await)?;
        let keys = self.metadata_keys();
        let metadata = instance.metadata.as_ref();
        if keys.text(metadata, "consumer") == Some(SandboxConsumer::Browser.as_str()) {
            return Err(Error::RuntimeConsumerRequired {
                resource: ResourceKind::Snapshot,
                consumer: SandboxConsumer::Browser,
            });
        }
        let state = self.result(mapping::classify(
            &instance,
            keys.lifetime(metadata),
            self.clock.as_ref(),
            keys.settings_conflict(&instance)?,
        ))?;
        if !matches!(
            state,
            InstanceState::Ready
                | InstanceState::Paused
                | InstanceState::Failed(FailureReason::PausedOneShot)
        ) || !matches!(
            instance.status,
            InstanceStatus::Running | InstanceStatus::Stopped | InstanceStatus::Sleeping
        ) {
            return Err(Error::SandboxStateConflict {
                state: state.sandbox_state(),
            });
        }
        Ok(())
    }
}

fn reconciliation_required() -> Error {
    Error::SnapshotReconciliationRequired {
        retained_sandbox: None,
    }
}
