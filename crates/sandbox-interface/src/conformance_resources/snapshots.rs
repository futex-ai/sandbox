//! Snapshot capture and recover-only identity tracking for conformance.

use std::mem;

use crate::{
    BackendCreateSnapshotRequest, BackendSnapshot, BackendSnapshotCreateOutcome,
    BackendSnapshotInventory, BackendSnapshotRecovery, Error, ProviderRef, Result,
    SandboxSnapshots, SnapshotState,
};

use super::{RECOVERY_INTERVAL, RECOVERY_WAITS, ledger::ConformanceResources};

impl<'a> ConformanceResources<'a> {
    /// Dispatches one snapshot create, then proves its correlated identity.
    pub(crate) async fn create_snapshot(
        &mut self,
        snapshots: &'a dyn SandboxSnapshots,
        request: BackendCreateSnapshotRequest,
    ) -> Result<BackendSnapshot> {
        self.pending_snapshots.push((snapshots, request.clone()));
        let (created, create_error) = match snapshots.create_snapshot(request.clone()).await {
            Ok(BackendSnapshotCreateOutcome::Created(snapshot)) => {
                self.track_snapshot(snapshots, &request.before, &snapshot.provider_ref)?;
                (Some(snapshot), None)
            }
            Ok(BackendSnapshotCreateOutcome::Refused(refusal)) => {
                self.pending_snapshots
                    .retain(|(_, pending)| pending != &request);
                return Err(Error::SnapshotCaptureRefused(refusal));
            }
            Ok(BackendSnapshotCreateOutcome::InProgress)
            | Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous) => (None, None),
            Err(error) => (None, Some(error)),
        };
        let mut waits_remaining = RECOVERY_WAITS;
        loop {
            match snapshots.recover_snapshot_create(request.clone()).await? {
                BackendSnapshotRecovery::Recovered(recovered) => {
                    self.track_snapshot(snapshots, &request.before, &recovered.provider_ref)?;
                    self.pending_snapshots
                        .retain(|(_, pending)| pending != &request);
                    if created
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.provider_ref != recovered.provider_ref)
                    {
                        return Err(Error::internal_message(
                            "backend snapshot recovery changed provider identity",
                        ));
                    }
                    if recovered.state != SnapshotState::Ready {
                        return Err(Error::SnapshotStateConflict {
                            state: recovered.state,
                        });
                    }
                    return Ok(recovered);
                }
                BackendSnapshotRecovery::InProgress if waits_remaining == 0 => {
                    return match create_error {
                        Some(error) => Err(error),
                        None => Err(snapshot_reconciliation_required()),
                    };
                }
                BackendSnapshotRecovery::InProgress => {
                    waits_remaining -= 1;
                    self.sleeper.sleep(RECOVERY_INTERVAL).await;
                }
                BackendSnapshotRecovery::ReconciliationRequired => {
                    return Err(snapshot_reconciliation_required());
                }
            }
        }
    }

    /// Attempts final recovery for each capture that still awaits an identity.
    pub(super) async fn recover_pending_snapshots(&mut self, first_error: &mut Option<Error>) {
        for (snapshots, request) in mem::take(&mut self.pending_snapshots) {
            let before = request.before.clone();
            match snapshots.recover_snapshot_create(request).await {
                Ok(BackendSnapshotRecovery::Recovered(snapshot)) => {
                    if let Err(error) =
                        self.track_snapshot(snapshots, &before, &snapshot.provider_ref)
                    {
                        first_error.get_or_insert(error);
                    }
                }
                Ok(BackendSnapshotRecovery::InProgress)
                | Ok(BackendSnapshotRecovery::ReconciliationRequired) => {
                    first_error.get_or_insert_with(snapshot_reconciliation_required);
                }
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
    }

    fn track_snapshot(
        &mut self,
        capability: &'a dyn SandboxSnapshots,
        before: &BackendSnapshotInventory,
        provider_ref: &ProviderRef,
    ) -> Result<()> {
        if before.snapshots.contains(provider_ref) {
            return Err(snapshot_reconciliation_required());
        }
        if !self
            .snapshots
            .iter()
            .any(|(_, tracked)| tracked == provider_ref)
        {
            self.snapshots.push((capability, provider_ref.clone()));
        }
        Ok(())
    }
}

fn snapshot_reconciliation_required() -> Error {
    Error::SnapshotReconciliationRequired {
        retained_sandbox: None,
    }
}
