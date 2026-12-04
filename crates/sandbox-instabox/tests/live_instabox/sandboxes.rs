//! Sandbox creation, immediate recovery identity, and readiness polling.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendCreateSandboxRequest, BackendManagedSandbox, BackendSandbox, Error, OperationId,
    ProviderRef, ResourceOwner, Result, SandboxConsumer, SandboxId, SandboxLifecycle,
    SandboxLifetime, SandboxNetworkPolicy, SandboxSizeSelection, SandboxState,
};
use tokio::time::{sleep, timeout};

use super::support::{LiveCase, LiveResult, LiveStage, PROFILE};

/// Delay between machine recovery, readiness, and deletion reads.
pub(super) const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Budget for each machine recovery, readiness, or deletion proof.
pub(super) const WAIT_BUDGET: Duration = Duration::from_secs(60);

/// Requests with an unknown outcome and machine identities for cleanup.
#[derive(Default)]
pub(super) struct SandboxLedger {
    /// Dispatched requests with no definitive outcome yet.
    pub(super) pending: Vec<BackendCreateSandboxRequest>,
    /// Unique machine identities in the order in which they were found.
    pub(super) confirmed: Vec<ProviderRef>,
}

impl SandboxLedger {
    /// Retains an exact machine identity until the cleanup pass.
    pub(super) fn track(&mut self, sandbox: &ProviderRef) {
        if !self.confirmed.contains(sandbox) {
            self.confirmed.push(sandbox.clone());
            eprintln!("InstaBox machine tracked: {}", sandbox.as_str());
        }
    }

    fn resolve(&mut self, request: &BackendCreateSandboxRequest, sandbox: Option<&BackendSandbox>) {
        if let Some(sandbox) = sandbox {
            self.track(&sandbox.provider_ref);
        }
        self.pending.retain(|pending| pending != request);
    }
}

impl LiveCase {
    /// Builds a runtime machine request with unique recovery identity.
    pub(super) fn sandbox_request(
        &self,
        owner: ResourceOwner,
        lifetime: SandboxLifetime,
        snapshot: Option<ProviderRef>,
        size: Option<SandboxSizeSelection>,
    ) -> BackendCreateSandboxRequest {
        BackendCreateSandboxRequest {
            sandbox_id: SandboxId::new(),
            operation_id: OperationId::new(),
            owner,
            consumer: SandboxConsumer::Runtime,
            lifetime,
            deployment_id: self.deployment_id.clone(),
            profile: PROFILE.to_owned(),
            size,
            network: SandboxNetworkPolicy::Open,
            snapshot_provider_ref: snapshot,
        }
    }

    /// Creates one sandbox and requires it to be ready for runtime work.
    pub(super) async fn create_ready(
        &self,
        request: BackendCreateSandboxRequest,
    ) -> LiveResult<BackendSandbox> {
        let sandbox = self.create_settled(request).await?;
        if sandbox.state != SandboxState::Ready {
            return Err(Error::SandboxStateConflict {
                state: sandbox.state,
            })
            .stage("wait for sandbox readiness");
        }
        Ok(sandbox)
    }

    /// Waits until the tracked machine leaves `Creating` so callers can inspect its evidence.
    pub(super) async fn create_settled(
        &self,
        request: BackendCreateSandboxRequest,
    ) -> LiveResult<BackendSandbox> {
        let sandbox = match self.create_sandbox(request.clone()).await {
            Ok(sandbox) => sandbox,
            Err(error) if create_refused(&error) => return Err(error).stage("create sandbox"),
            Err(error) => {
                eprintln!("InstaBox sandbox create requires recovery: {error}");
                recover_only(self, &request)
                    .await
                    .stage("recover sandbox create")?
                    .ok_or(error)
                    .stage("create sandbox")?
            }
        };
        wait_while_creating(self, sandbox)
            .await
            .stage("wait for sandbox to leave Creating")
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
        eprintln!(
            "InstaBox sandbox create operation: {}",
            request.operation_id
        );
        let result = self.backend.create_sandbox(request.clone()).await;
        match &result {
            Ok(sandbox) => self
                .sandboxes
                .lock()
                .unwrap()
                .resolve(&request, Some(sandbox)),
            Err(error) if create_refused(error) => {
                self.sandboxes.lock().unwrap().resolve(&request, None);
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
        let recovered = self.backend.recover_sandbox_create(request.clone()).await?;
        if let Some(sandbox) = &recovered {
            self.sandboxes
                .lock()
                .unwrap()
                .resolve(&request, Some(sandbox));
        }
        Ok(recovered)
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
        Error::SandboxCreateNotSent { .. }
            | Error::SandboxStartRefused { .. }
            | Error::UnsupportedSizeSelection { .. }
    )
}

/// Polls only recovery reads until the machine identity is known or the budget expires.
pub(super) async fn recover_only(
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

async fn wait_while_creating(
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
                    "InstaBox readiness check changed machine identity",
                ));
            }
        }
        Ok(sandbox)
    })
    .await
    .unwrap_or(Err(Error::SandboxStateConflict {
        state: SandboxState::Creating,
    }))
}
