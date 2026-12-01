//! Retained sandbox requests, read-only recovery, and verified deletion.

use std::{io, mem, time::Duration};

use async_trait::async_trait;
use sandbox_interface::{
    BackendCreateSandboxRequest, BackendManagedSandbox, BackendSandbox, Error, OperationId,
    ProviderRef, ResourceKind, ResourceOwner, Result, SandboxConsumer, SandboxId, SandboxLifecycle,
    SandboxLifetime, SandboxNetworkPolicy, SandboxState,
};
use tokio::time::{sleep, timeout};

use super::support::{LiveCase, LiveResult, LiveStage, PROFILE};

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const WAIT_BUDGET: Duration = Duration::from_secs(60);

/// A ledger of all attempted and confirmed creates in one case.
#[derive(Default)]
pub(super) struct SandboxResources {
    pending: Vec<BackendCreateSandboxRequest>,
    confirmed: Vec<ProviderRef>,
}

impl SandboxResources {
    fn track(&mut self, sandbox: ProviderRef) {
        if !self.confirmed.contains(&sandbox) {
            eprintln!("Boat sandbox tracked: {}", sandbox.as_str());
            self.confirmed.push(sandbox);
        }
    }

    fn resolve(&mut self, request: &BackendCreateSandboxRequest, sandbox: Option<&BackendSandbox>) {
        self.pending.retain(|pending| pending != request);
        if let Some(sandbox) = sandbox {
            self.track(sandbox.provider_ref.clone());
        }
    }
}

impl LiveCase {
    /// Makes one request that can be replayed through recovery reads only.
    pub(super) fn sandbox_request(
        &self,
        owner: ResourceOwner,
        snapshot: Option<ProviderRef>,
    ) -> BackendCreateSandboxRequest {
        BackendCreateSandboxRequest {
            sandbox_id: SandboxId::new(),
            operation_id: OperationId::new(),
            owner,
            consumer: SandboxConsumer::Runtime,
            lifetime: SandboxLifetime::IdleAutoPause,
            deployment_id: self.deployment_id.clone(),
            profile: PROFILE.to_owned(),
            size: None,
            network: SandboxNetworkPolicy::Open,
            snapshot_provider_ref: snapshot,
        }
    }

    /// Creates one idle sandbox and waits for it to accept runtime operations.
    pub(super) async fn create_ready(
        &self,
        request: BackendCreateSandboxRequest,
    ) -> LiveResult<BackendSandbox> {
        let sandbox = match self.create_sandbox(request.clone()).await {
            Ok(sandbox) => sandbox,
            Err(error) if create_refused(&error) => return Err(error).stage("create sandbox"),
            Err(error) => {
                eprintln!("Boat sandbox create requires recovery: {error}");
                let recovered = recover_only(&self.backend, &request)
                    .await
                    .stage("recover sandbox create")?;
                let sandbox = recovered.ok_or(error).stage("create sandbox")?;
                self.sandboxes
                    .lock()
                    .unwrap()
                    .resolve(&request, Some(&sandbox));
                sandbox
            }
        };
        wait_ready(&self.backend, sandbox)
            .await
            .stage("wait for sandbox readiness")
    }

    /// Retries pending requests and verifies that all exact IDs and labels are absent.
    pub(super) async fn cleanup_sandboxes(&mut self) -> LiveResult<()> {
        let mut resources = mem::take(self.sandboxes.get_mut().unwrap());
        let mut result = Ok(());
        let mut unresolved = Vec::new();
        for request in mem::take(&mut resources.pending) {
            match recover_only(&self.backend, &request).await {
                Ok(Some(sandbox)) => resources.track(sandbox.provider_ref),
                Ok(None) => unresolved.push(request),
                Err(error) => {
                    eprintln!("Boat sandbox cleanup recovery: {error}");
                    unresolved.push(request);
                }
            }
        }
        if !unresolved.is_empty() {
            match self.inventory().await {
                Ok(rows) => {
                    for row in rows {
                        if unresolved.iter().any(|request| {
                            row.operation_id == Some(request.operation_id)
                                && row.sandbox_id == Some(request.sandbox_id)
                        }) {
                            resources.track(row.provider_ref);
                        }
                    }
                }
                Err(error) => result = Err(error),
            }
        }
        for sandbox in resources.confirmed.into_iter().rev() {
            let deletion = self.backend.destroy_sandbox(sandbox.clone()).await;
            if let Err(error) = deletion.stage("destroy sandbox") {
                eprintln!("{error}");
                result = result.and(Err(error));
            }
            let absence = confirm_absent(&self.backend, sandbox).await;
            result = result.and(absence);
        }
        let remaining = self.inventory().await?;
        eprintln!(
            "Boat sandbox inventory for sandbox.deployment={}: {} remaining",
            self.deployment_id,
            remaining.len()
        );
        result.and(if remaining.is_empty() {
            Ok(())
        } else {
            Err(io::Error::other("Boat live deployment still has sandboxes"))
        })
    }

    async fn inventory(&self) -> LiveResult<Vec<BackendManagedSandbox>> {
        self.backend
            .list_managed_sandboxes(self.deployment_id.clone())
            .await
            .stage("list sandboxes by live deployment")
    }
}

#[async_trait]
impl SandboxLifecycle for LiveCase {
    async fn create_sandbox(
        &self,
        mut request: BackendCreateSandboxRequest,
    ) -> Result<BackendSandbox> {
        request.deployment_id.clone_from(&self.deployment_id);
        self.sandboxes.lock().unwrap().pending.push(request.clone());
        eprintln!("Boat sandbox create operation: {}", request.operation_id);
        let result = self.backend.create_sandbox(request.clone()).await;
        match &result {
            Ok(sandbox) => self
                .sandboxes
                .lock()
                .unwrap()
                .resolve(&request, Some(sandbox)),
            Err(error) if create_refused(error) => {
                self.sandboxes.lock().unwrap().resolve(&request, None)
            }
            Err(_) => {}
        }
        result
    }

    async fn recover_sandbox_create(
        &self,
        mut request: BackendCreateSandboxRequest,
    ) -> Result<Option<BackendSandbox>> {
        request.deployment_id.clone_from(&self.deployment_id);
        let Some(sandbox) = self.backend.recover_sandbox_create(request.clone()).await? else {
            return Ok(None);
        };
        self.sandboxes
            .lock()
            .unwrap()
            .resolve(&request, Some(&sandbox));
        wait_ready(&self.backend, sandbox).await.map(Some)
    }

    async fn list_managed_sandboxes(
        &self,
        deployment_id: String,
    ) -> Result<Vec<BackendManagedSandbox>> {
        self.backend.list_managed_sandboxes(deployment_id).await
    }

    async fn inspect_sandbox(&self, sandbox: ProviderRef) -> Result<BackendSandbox> {
        self.backend.inspect_sandbox(sandbox).await
    }

    async fn destroy_sandbox(&self, sandbox: ProviderRef) -> Result<()> {
        self.backend.destroy_sandbox(sandbox).await
    }
}

fn create_refused(error: &Error) -> bool {
    matches!(
        error,
        Error::SandboxCreateNotSent { .. } | Error::SandboxStartRefused { .. }
    )
}

async fn recover_only(
    lifecycle: &dyn SandboxLifecycle,
    request: &BackendCreateSandboxRequest,
) -> Result<Option<BackendSandbox>> {
    timeout(WAIT_BUDGET, async {
        loop {
            if let Some(sandbox) = lifecycle.recover_sandbox_create(request.clone()).await? {
                return Ok(Some(sandbox));
            }
            sleep(POLL_INTERVAL).await;
        }
    })
    .await
    .unwrap_or(Ok(None))
}

async fn wait_ready(
    lifecycle: &dyn SandboxLifecycle,
    mut sandbox: BackendSandbox,
) -> Result<BackendSandbox> {
    let id = sandbox.provider_ref.clone();
    timeout(WAIT_BUDGET, async {
        while sandbox.state == SandboxState::Creating {
            sleep(POLL_INTERVAL).await;
            sandbox = lifecycle.inspect_sandbox(id.clone()).await?;
            if sandbox.provider_ref != id {
                return Err(Error::internal_message(
                    "Boat sandbox inspection changed identity",
                ));
            }
        }
        if sandbox.state != SandboxState::Ready {
            return Err(Error::SandboxStateConflict {
                state: sandbox.state,
            });
        }
        Ok(sandbox)
    })
    .await
    .unwrap_or(Err(Error::SandboxStateConflict {
        state: SandboxState::Creating,
    }))
}

async fn confirm_absent(lifecycle: &dyn SandboxLifecycle, sandbox: ProviderRef) -> LiveResult<()> {
    timeout(WAIT_BUDGET, async {
        loop {
            match lifecycle.inspect_sandbox(sandbox.clone()).await {
                Err(Error::NotFound {
                    resource: ResourceKind::Sandbox,
                }) => {
                    eprintln!("Boat sandbox {}: GET 404 after cleanup", sandbox.as_str());
                    return Ok(());
                }
                Err(error) => return Err(error).stage("inspect deleted sandbox"),
                Ok(_) => sleep(POLL_INTERVAL).await,
            }
        }
    })
    .await
    .stage("wait for deleted sandbox to disappear")?
}
