//! Instance tracking for shared probes and read-only recovery for cleanup.

use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    mem,
    time::Duration,
};

use async_trait::async_trait;
use sandbox_interface::{
    BackendCreateSandboxRequest, BackendManagedSandbox, BackendSandbox, Error, OperationId,
    ProviderRef, ResourceKind, ResourceOwner, Result, SandboxConsumer, SandboxId, SandboxLifecycle,
    SandboxLifetime, SandboxNetworkPolicy, SandboxState,
};
use tokio::time::{sleep, timeout};

use super::support::{LiveCase, LiveResult, LiveStage, PROFILE};

const RECOVERY_BUDGET: Duration = Duration::from_secs(90);
const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Outstanding mutations and the deletion state of each acknowledged instance.
#[derive(Default)]
pub(super) struct SandboxResources {
    pending: HashSet<OperationId>,
    instances: HashMap<ProviderRef, bool>,
}

impl SandboxResources {
    fn track(&mut self, operation: OperationId, reference: &ProviderRef) {
        self.instances.entry(reference.clone()).or_insert(false);
        self.pending.remove(&operation);
    }
}

impl LiveCase {
    /// Creates an idle sandbox request in this test's deployment.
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
            deployment_id: self.deployment.clone(),
            profile: PROFILE.to_owned(),
            size: None,
            network: SandboxNetworkPolicy::Open,
            snapshot_provider_ref: snapshot,
        }
    }

    /// Requires the create acknowledgment to prove a running instance.
    pub(super) async fn create_ready(
        &self,
        request: BackendCreateSandboxRequest,
    ) -> LiveResult<BackendSandbox> {
        let sandbox = self.create_sandbox(request).await.stage("create sandbox")?;
        assert_eq!(sandbox.state, SandboxState::Ready);
        Ok(sandbox)
    }

    /// Attempts every deletion even when an ambiguous create cannot be resolved.
    pub(super) async fn cleanup_sandboxes(&mut self) -> LiveResult<()> {
        let mut resources = mem::take(self.sandboxes.get_mut().unwrap());
        let mut cleanup = self.discover_pending_instances(&mut resources).await;
        for (reference, destroyed) in resources.instances {
            if !destroyed {
                let result = destroy_and_confirm(&self.backend, reference)
                    .await
                    .stage("destroy sandbox");
                if let Err(error) = &result {
                    eprintln!("Agent37 live cleanup: {error}");
                }
                cleanup = cleanup.and(result);
            }
        }
        cleanup
    }

    async fn discover_pending_instances(&self, resources: &mut SandboxResources) -> LiveResult<()> {
        if resources.pending.is_empty() {
            return Ok(());
        }
        let marker = format!("{}_", self.conventions.metadata_key_prefix());
        let mut recovered = 0;
        timeout(RECOVERY_BUDGET, async {
            loop {
                for row in self.control.instances().await? {
                    let owned = row["metadata"].as_object().is_some_and(|metadata| {
                        metadata.keys().any(|key| key.starts_with(&marker))
                    });
                    if owned
                        && let Some(id) = row["id"].as_str()
                        && let Entry::Vacant(entry) =
                            resources.instances.entry(ProviderRef::new(id))
                    {
                        entry.insert(false);
                        recovered += 1;
                    }
                }
                if recovered >= resources.pending.len() {
                    return Ok(());
                }
                sleep(POLL_INTERVAL).await;
            }
        })
        .await
        .stage("find unacknowledged creates under the live metadata prefix")?
    }
}

#[async_trait]
impl SandboxLifecycle for LiveCase {
    async fn create_sandbox(
        &self,
        mut request: BackendCreateSandboxRequest,
    ) -> Result<BackendSandbox> {
        request.deployment_id.clone_from(&self.deployment);
        let operation = request.operation_id;
        self.sandboxes.lock().unwrap().pending.insert(operation);
        let result = self.backend.create_sandbox(request).await;
        let mut resources = self.sandboxes.lock().unwrap();
        match &result {
            Ok(sandbox) => resources.track(operation, &sandbox.provider_ref),
            Err(
                Error::SandboxCreateNotSent { .. }
                | Error::SandboxStartRefused { .. }
                | Error::UnsupportedSizeSelection { .. },
            ) => {
                resources.pending.remove(&operation);
            }
            Err(_) => {}
        }
        result
    }

    async fn recover_sandbox_create(
        &self,
        mut request: BackendCreateSandboxRequest,
    ) -> Result<Option<BackendSandbox>> {
        request.deployment_id.clone_from(&self.deployment);
        let operation = request.operation_id;
        let result = self.backend.recover_sandbox_create(request).await?;
        if let Some(sandbox) = &result {
            self.sandboxes
                .lock()
                .unwrap()
                .track(operation, &sandbox.provider_ref);
        }
        Ok(result)
    }

    async fn list_managed_sandboxes(
        &self,
        _deployment_id: String,
    ) -> Result<Vec<BackendManagedSandbox>> {
        self.backend
            .list_managed_sandboxes(self.deployment.clone())
            .await
    }

    async fn inspect_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        self.backend.inspect_sandbox(provider_ref).await
    }

    async fn destroy_sandbox(&self, provider_ref: ProviderRef) -> Result<()> {
        destroy_and_confirm(&self.backend, provider_ref.clone()).await?;
        if let Some(destroyed) = self
            .sandboxes
            .lock()
            .unwrap()
            .instances
            .get_mut(&provider_ref)
        {
            *destroyed = true;
        }
        Ok(())
    }
}

async fn destroy_and_confirm(
    lifecycle: &dyn SandboxLifecycle,
    reference: ProviderRef,
) -> Result<()> {
    lifecycle.destroy_sandbox(reference.clone()).await?;
    match lifecycle.inspect_sandbox(reference).await {
        Err(Error::NotFound {
            resource: ResourceKind::Sandbox,
        }) => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err(Error::internal_message(
            "live instance remains after deletion",
        )),
    }
}
