//! Machine cleanup with exact correlation and deletion proofs.

use std::{collections::HashSet, io, mem, sync::PoisonError};

use sandbox_interface::{
    BackendManagedSandbox, Error, ProviderRef, ResourceKind, SandboxLifecycle, SandboxState,
};
use tokio::time::{sleep, timeout};

use super::{
    sandboxes::{POLL_INTERVAL, WAIT_BUDGET, recover_only},
    support::{LiveCase, LiveResult, LiveStage},
};

impl LiveCase {
    /// Recovers uncertain creates, attempts all deletions, and checks the final inventory.
    pub(super) async fn cleanup_sandboxes(&mut self) -> Vec<io::Error> {
        let mut ledger = mem::take(
            self.sandboxes
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner),
        );
        let mut errors = Vec::new();
        let mut unresolved = Vec::new();
        for request in mem::take(&mut ledger.pending) {
            match recover_only(&self.backend, &request)
                .await
                .stage("recover pending sandbox for cleanup")
            {
                Ok(Some(sandbox)) => ledger.track(&sandbox.provider_ref),
                Ok(None) => unresolved.push(request),
                Err(error) => {
                    errors.push(error);
                    unresolved.push(request);
                }
            }
        }
        if !unresolved.is_empty() {
            match self.inventory().await {
                Ok(rows) => {
                    let mut matched = HashSet::new();
                    for row in rows {
                        if unresolved.iter().any(|request| {
                            row.operation_id == Some(request.operation_id)
                                && row.sandbox_id == Some(request.sandbox_id)
                        }) {
                            ledger.track(&row.provider_ref);
                            matched.insert((row.operation_id, row.sandbox_id));
                        }
                    }
                    for request in unresolved {
                        if !matched
                            .contains(&(Some(request.operation_id), Some(request.sandbox_id)))
                        {
                            let message = format!(
                                "InstaBox machine create {} stays unresolved",
                                request.operation_id
                            );
                            eprintln!("{message}");
                            errors.push(io::Error::other(message));
                        }
                    }
                }
                Err(error) => errors.push(error),
            }
        }
        for sandbox in ledger.confirmed.into_iter().rev() {
            let deletion = self
                .backend
                .destroy_sandbox(sandbox.clone())
                .await
                .stage("destroy sandbox");
            errors.extend(deletion.err());
            errors.extend(confirm_absent(&self.backend, &sandbox).await.err());
        }
        errors.extend(self.check_final_inventory().await.err());
        errors
    }

    async fn inventory(&self) -> LiveResult<Vec<BackendManagedSandbox>> {
        self.backend
            .list_managed_sandboxes(self.deployment_id.clone())
            .await
            .stage("list sandboxes by live deployment")
    }

    async fn check_final_inventory(&self) -> LiveResult<()> {
        let rows = self.inventory().await?;
        let remaining = rows
            .iter()
            .filter(|row| row.state != SandboxState::Destroyed)
            .count();
        eprintln!(
            "InstaBox deployment {}: {} inventory rows, {remaining} remaining",
            self.deployment_id,
            rows.len(),
        );
        if remaining != 0 {
            return Err(io::Error::other(
                "InstaBox live deployment still has sandboxes",
            ));
        }
        Ok(())
    }
}

async fn confirm_absent(lifecycle: &dyn SandboxLifecycle, sandbox: &ProviderRef) -> LiveResult<()> {
    timeout(WAIT_BUDGET, async {
        loop {
            match lifecycle.inspect_sandbox(sandbox.clone()).await {
                Err(Error::NotFound {
                    resource: ResourceKind::Sandbox,
                }) => {
                    eprintln!(
                        "InstaBox machine {}: GET 404 after cleanup",
                        sandbox.as_str()
                    );
                    return Ok(());
                }
                Err(error) => return Err(error).stage("inspect deleted sandbox"),
                Ok(row) if row.provider_ref != *sandbox => {
                    return Err(io::Error::other(
                        "sandbox deletion check changed machine identity",
                    ));
                }
                Ok(row) if row.state == SandboxState::Destroyed => {
                    eprintln!(
                        "InstaBox machine {}: Destroyed after cleanup",
                        sandbox.as_str()
                    );
                    return Ok(());
                }
                Ok(_) => sleep(POLL_INTERVAL).await,
            }
        }
    })
    .await
    .stage("wait for deleted sandbox to disappear")?
}
