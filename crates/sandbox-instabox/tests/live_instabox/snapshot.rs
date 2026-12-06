//! Saved snapshot capture, recovery, and verified cleanup.

use std::{
    io,
    time::{Duration, Instant},
};

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotCreateOutcome, BackendSnapshotRecovery, Error, OperationId, ProviderRef,
    ResourceKind, ResourceOwner, SandboxLifetime, SandboxSizeSelection, SandboxSnapshots,
    SandboxTerminals, SnapshotId, SnapshotState,
};
use tokio::time::{sleep, timeout};

use super::support::{LIVE_SIZE, LiveCase, LiveResult, LiveStage};

const SNAPSHOT_READY_BUDGET: Duration = Duration::from_secs(600);
const SNAPSHOT_RECOVERY_INTERVAL: Duration = Duration::from_secs(5);
const SNAPSHOT_CLEANUP_BUDGET: Duration = Duration::from_secs(60);
const SNAPSHOT_DELETE_INTERVAL: Duration = Duration::from_secs(1);

/// Original capture request and its confirmed identity, if known.
pub(super) struct SnapshotCapture {
    request: BackendCreateSnapshotRequest,
    provider_ref: Option<ProviderRef>,
}

impl SnapshotCapture {
    fn track(&mut self, snapshot: &ProviderRef) {
        self.provider_ref = Some(snapshot.clone());
        eprintln!("InstaBox snapshot tracked: {}", snapshot.as_str());
    }

    fn inspection(&self, provider_ref: ProviderRef) -> BackendInspectSnapshotRequest {
        BackendInspectSnapshotRequest {
            provider_ref,
            source_provider_ref: self.request.source_provider_ref.clone(),
            correlation_name: self.request.correlation_name.clone(),
        }
    }
}

impl LiveCase {
    /// Captures a new snapshot and waits for InstaBox to report it ready.
    pub(super) async fn capture_snapshot(
        &mut self,
        source: ProviderRef,
    ) -> LiveResult<ProviderRef> {
        assert!(
            self.snapshot.is_none(),
            "the case already dispatched a snapshot capture"
        );
        let correlation_name = self.deployment_id.clone();
        let before = self
            .backend
            .snapshot_inventory(source.clone(), correlation_name.clone())
            .await
            .stage("inspect snapshot inventory before capture")?;
        if !before.snapshots.is_empty() {
            return Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None,
            })
            .stage("live snapshot correlation already exists");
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
            "InstaBox snapshot capture requested: {}",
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
                recover_only(&self.backend, &request, SNAPSHOT_READY_BUDGET)
                    .await?
                    .ok_or(Error::SnapshotStateConflict {
                        state: SnapshotState::Creating,
                    })
                    .stage("wait for saved snapshot readiness")?
            }
        };
        capture.track(&snapshot.provider_ref);
        if snapshot.state != SnapshotState::Ready {
            return Err(Error::SnapshotStateConflict {
                state: snapshot.state,
            })
            .stage("wait for saved snapshot readiness");
        }
        Ok(snapshot.provider_ref)
    }

    /// Finds a pending capture before cleanup deletes its source machine.
    pub(super) async fn recover_pending_snapshot(&mut self) -> LiveResult<()> {
        let Some(capture) = self
            .snapshot
            .as_mut()
            .filter(|capture| capture.provider_ref.is_none())
        else {
            return Ok(());
        };
        eprintln!(
            "InstaBox snapshot cleanup correlation: {}",
            capture.request.correlation_name
        );
        if let Some(snapshot) =
            recover_only(&self.backend, &capture.request, SNAPSHOT_CLEANUP_BUDGET).await?
        {
            capture.track(&snapshot.provider_ref);
            return Ok(());
        }
        let inventory = self
            .backend
            .snapshot_inventory(
                capture.request.source_provider_ref.clone(),
                capture.request.correlation_name.clone(),
            )
            .await
            .stage("list pending saved snapshot")?;
        match inventory.snapshots.as_slice() {
            [] => {
                eprintln!(
                    "InstaBox saved snapshot capture stays unresolved for correlation {}",
                    capture.request.correlation_name
                );
                Err(Error::SnapshotReconciliationRequired {
                    retained_sandbox: None,
                })
                .stage("saved snapshot capture stays unresolved")
            }
            [candidate] => {
                let snapshot = self
                    .control
                    .get_snapshot(candidate.as_str())
                    .await
                    .stage("read pending saved snapshot")?;
                let request = &capture.request;
                let marker = snapshot_operation_marker(request.operation_id);
                if snapshot.id != candidate.as_str()
                    || snapshot.name != request.correlation_name
                    || snapshot.source_machine_id != request.source_provider_ref.as_str()
                    || snapshot.description.as_deref() != Some(marker.as_str())
                {
                    eprintln!(
                        "InstaBox pending snapshot {} needs reconciliation for correlation {}",
                        candidate.as_str(),
                        request.correlation_name
                    );
                    return Err(Error::SnapshotReconciliationRequired {
                        retained_sandbox: None,
                    })
                    .stage("pending saved snapshot has another operation marker");
                }
                capture.track(candidate);
                Ok(())
            }
            _ => Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None,
            })
            .stage("list pending saved snapshot"),
        }
    }

    /// Deletes the tracked snapshot and confirms that inspection returns 404.
    pub(super) async fn cleanup_snapshot(&self) -> Vec<io::Error> {
        let Some(capture) = &self.snapshot else {
            return Vec::new();
        };
        let Some(snapshot) = &capture.provider_ref else {
            return Vec::new();
        };
        let deletion = self
            .backend
            .delete_snapshot(snapshot.clone())
            .await
            .stage("delete saved snapshot");
        let proof = confirm_absent(&self.backend, capture.inspection(snapshot.clone())).await;
        [deletion, proof]
            .into_iter()
            .filter_map(Result::err)
            .collect()
    }

    /// Restores a new machine at the explicit live size and removes inherited terminal state.
    pub(super) async fn restore_snapshot(
        &self,
        owner: ResourceOwner,
        source: &ProviderRef,
        snapshot: ProviderRef,
    ) -> LiveResult<ProviderRef> {
        let request = self.sandbox_request(
            owner,
            SandboxLifetime::IdleAutoPause,
            Some(snapshot),
            Some(SandboxSizeSelection::ProviderSize(LIVE_SIZE.to_owned())),
        );
        let restored = self.create_ready(request).await?.provider_ref;
        assert!(
            restored != *source,
            "snapshot restore reused the source machine"
        );
        let started = Instant::now();
        let cleanup = self
            .backend
            .clean_restored_terminals(restored.clone())
            .await;
        eprintln!(
            "InstaBox restored terminal cleanup: {:.2}s",
            started.elapsed().as_secs_f64()
        );
        cleanup.stage("clean restored terminals")?;
        Ok(restored)
    }
}

/// Builds the operation marker documented in Saved Snapshots in `docs/instabox-adapter.md`.
fn snapshot_operation_marker(operation_id: OperationId) -> String {
    format!("sandbox-operation:{operation_id}")
}

async fn recover_only(
    snapshots: &dyn SandboxSnapshots,
    request: &BackendCreateSnapshotRequest,
    budget: Duration,
) -> LiveResult<Option<BackendSnapshot>> {
    timeout(budget, async {
        loop {
            match snapshots
                .recover_snapshot_create(request.clone())
                .await
                .stage("recover saved snapshot")?
            {
                BackendSnapshotRecovery::Recovered(snapshot) => return Ok(Some(snapshot)),
                BackendSnapshotRecovery::ReconciliationRequired => {
                    return Err(Error::SnapshotReconciliationRequired {
                        retained_sandbox: None,
                    })
                    .stage("recover saved snapshot");
                }
                BackendSnapshotRecovery::InProgress => sleep(SNAPSHOT_RECOVERY_INTERVAL).await,
            }
        }
    })
    .await
    .unwrap_or(Ok(None))
}

async fn confirm_absent(
    snapshots: &dyn SandboxSnapshots,
    request: BackendInspectSnapshotRequest,
) -> LiveResult<()> {
    timeout(SNAPSHOT_CLEANUP_BUDGET, async {
        loop {
            match snapshots.inspect_snapshot(request.clone()).await {
                Err(Error::NotFound {
                    resource: ResourceKind::Snapshot,
                }) => {
                    eprintln!(
                        "InstaBox snapshot {}: GET 404 after cleanup",
                        request.provider_ref.as_str()
                    );
                    return Ok(());
                }
                Err(error) => return Err(error).stage("inspect deleted snapshot"),
                Ok(_) => sleep(SNAPSHOT_DELETE_INTERVAL).await,
            }
        }
    })
    .await
    .stage("wait for deleted snapshot to disappear")?
}
