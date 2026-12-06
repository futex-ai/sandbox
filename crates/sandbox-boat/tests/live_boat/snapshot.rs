//! One exact-name snapshot capture with recover-only polling and verified deletion.

use std::{io, time::Duration};

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotCreateOutcome, BackendSnapshotRecovery, Error, OperationId, ProviderRef,
    ResourceKind, SandboxSnapshots, SnapshotId, SnapshotState,
};
use tokio::time::{sleep, timeout};

use super::support::{LiveCase, LiveResult, LiveStage};

/// The original capture request and any provider acknowledgment.
pub(super) struct SnapshotCapture {
    request: BackendCreateSnapshotRequest,
    provider_ref: Option<ProviderRef>,
}

impl LiveCase {
    /// Saves the test source and waits for Boat to make its snapshot ready.
    pub(super) async fn capture_snapshot(
        &mut self,
        source: ProviderRef,
    ) -> LiveResult<ProviderRef> {
        let correlation_name = self.deployment_id.clone();
        let before = self
            .backend
            .snapshot_inventory(source.clone(), correlation_name.clone())
            .await
            .stage("inspect snapshot inventory before capture")?;
        if !before.snapshots.is_empty() {
            return Err(io::Error::other(
                "Boat live snapshot correlation already exists",
            ));
        }
        let request = BackendCreateSnapshotRequest {
            snapshot_id: SnapshotId::new(),
            operation_id: OperationId::new(),
            source_provider_ref: source,
            correlation_name,
            before,
        };
        let capture = self.snapshot.insert(SnapshotCapture {
            request: request.clone(),
            provider_ref: None,
        });
        eprintln!(
            "Boat snapshot capture requested: {}",
            request.correlation_name
        );
        let snapshot = match self
            .backend
            .create_snapshot(request.clone())
            .await
            .stage("create saved snapshot")?
        {
            BackendSnapshotCreateOutcome::Created(snapshot) => snapshot,
            BackendSnapshotCreateOutcome::Refused(refusal) => {
                self.snapshot = None;
                return Err(Error::SnapshotCaptureRefused(refusal)).stage("create saved snapshot");
            }
            BackendSnapshotCreateOutcome::InProgress
            | BackendSnapshotCreateOutcome::DeliveryAmbiguous => {
                recover_only(&self.backend, &request, Duration::from_secs(300)).await?
            }
        };
        capture.provider_ref = Some(snapshot.provider_ref.clone());
        eprintln!("Boat snapshot tracked: {}", snapshot.provider_ref.as_str());
        if snapshot.state != SnapshotState::Ready {
            return Err(Error::SnapshotStateConflict {
                state: snapshot.state,
            })
            .stage("wait for saved snapshot readiness");
        }
        Ok(snapshot.provider_ref)
    }

    /// Retries recovery before the sandbox that supplied the disk is deleted.
    pub(super) async fn recover_pending_snapshot(&mut self) -> LiveResult<()> {
        let Some(capture) = self
            .snapshot
            .as_mut()
            .filter(|capture| capture.provider_ref.is_none())
        else {
            return Ok(());
        };
        match recover_only(&self.backend, &capture.request, Duration::from_secs(60)).await {
            Ok(snapshot) => capture.provider_ref = Some(snapshot.provider_ref),
            Err(error) => {
                eprintln!("Boat snapshot cleanup recovery: {error}");
                let Some(provider_ref) = capture.find_pending(&self.backend).await? else {
                    return Ok(());
                };
                match self
                    .backend
                    .inspect_snapshot(capture.inspection(provider_ref))
                    .await
                {
                    Ok(snapshot) => capture.provider_ref = Some(snapshot.provider_ref),
                    Err(Error::NotFound {
                        resource: ResourceKind::Snapshot,
                    }) => {
                        eprintln!(
                            "Boat snapshot correlation {}: GET 404 after recovery",
                            capture.request.correlation_name
                        );
                    }
                    Err(error) => return Err(error).stage("inspect pending saved snapshot"),
                }
            }
        }
        Ok(())
    }

    /// Deletes the confirmed saved snapshot and checks its exact name is absent.
    pub(super) async fn cleanup_snapshot(&self) -> LiveResult<()> {
        let Some(capture) = &self.snapshot else {
            return Ok(());
        };
        let Some(snapshot) = &capture.provider_ref else {
            return Ok(());
        };
        let deletion = self
            .backend
            .delete_snapshot(snapshot.clone())
            .await
            .stage("delete saved snapshot");
        let proof = match self
            .backend
            .inspect_snapshot(capture.inspection(snapshot.clone()))
            .await
        {
            Err(Error::NotFound {
                resource: ResourceKind::Snapshot,
            }) => {
                eprintln!("Boat snapshot {}: GET 404 after cleanup", snapshot.as_str());
                Ok(())
            }
            Err(error) => Err(error).stage("inspect deleted saved snapshot"),
            Ok(_) => Err(io::Error::other(
                "Boat live snapshot still exists after delete",
            )),
        };
        deletion.and(proof)
    }
}

impl SnapshotCapture {
    async fn find_pending(
        &self,
        snapshots: &dyn SandboxSnapshots,
    ) -> LiveResult<Option<ProviderRef>> {
        let inventory = snapshots
            .snapshot_inventory(
                self.request.source_provider_ref.clone(),
                self.request.correlation_name.clone(),
            )
            .await
            .stage("list pending saved snapshots")?;
        let suffix = format!("-{}", self.request.operation_id.as_uuid().simple());
        let mut candidates = inventory
            .snapshots
            .into_iter()
            .filter(|reference| reference.as_str().ends_with(&suffix));
        let candidate = candidates.next();
        if candidates.next().is_some() {
            return Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None,
            })
            .stage("list pending saved snapshots");
        }
        Ok(candidate)
    }

    fn inspection(&self, provider_ref: ProviderRef) -> BackendInspectSnapshotRequest {
        BackendInspectSnapshotRequest {
            provider_ref,
            source_provider_ref: self.request.source_provider_ref.clone(),
            correlation_name: self.request.correlation_name.clone(),
        }
    }
}

async fn recover_only(
    snapshots: &dyn SandboxSnapshots,
    request: &BackendCreateSnapshotRequest,
    budget: Duration,
) -> LiveResult<BackendSnapshot> {
    timeout(budget, async {
        loop {
            match snapshots
                .recover_snapshot_create(request.clone())
                .await
                .stage("recover saved snapshot")?
            {
                BackendSnapshotRecovery::Recovered(snapshot) => return Ok(snapshot),
                BackendSnapshotRecovery::ReconciliationRequired => {
                    return Err(io::Error::other(
                        "Boat saved snapshot requires reconciliation",
                    ));
                }
                BackendSnapshotRecovery::InProgress => sleep(Duration::from_secs(1)).await,
            }
        }
    })
    .await
    .stage("wait for saved snapshot capture")?
}
