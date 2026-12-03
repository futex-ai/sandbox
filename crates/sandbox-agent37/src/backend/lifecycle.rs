//! One-mutation creation, recover-only inventory, and idempotent cleanup.

use async_trait::async_trait;
use sandbox_interface::{
    BackendCreateSandboxRequest, BackendManagedSandbox, BackendSandbox, Error, ProviderRef,
    ResourceKind, Result, SandboxConsumer, SandboxLifecycle, SandboxState,
};

use crate::{
    control::{CreateInstance, DeleteTarget, Instance, InstanceStatus},
    error::{Error as AdapterError, Result as AdapterResult},
    transport::InstanceId,
};

use super::{Agent37SandboxBackend, identity::MetadataKeys, mapping, validation};

#[async_trait]
impl SandboxLifecycle for Agent37SandboxBackend {
    async fn create_sandbox(&self, request: BackendCreateSandboxRequest) -> Result<BackendSandbox> {
        let keys = self.metadata_keys();
        let expected = match validation::create_instance(&self.config, &request, &keys) {
            Ok(expected) => expected,
            Err(source) => return Err(not_sent(source)),
        };
        let instance = match self.control.create(&expected).await {
            Ok(instance) => instance,
            Err(error @ AdapterError::InvalidRequest) => return Err(not_sent(self.failure(error))),
            Err(error) => return Err(self.failure(error)),
        };
        if instance.status != InstanceStatus::Running
            || instance.metadata.as_ref() != Some(&expected.metadata)
            || !matches_settings(&expected, &instance)
            || !instance.has_open_network()
        {
            return Err(self.failure(AdapterError::Unavailable));
        }
        self.sandbox(instance, &keys, false)
    }

    async fn recover_sandbox_create(
        &self,
        request: BackendCreateSandboxRequest,
    ) -> Result<Option<BackendSandbox>> {
        let keys = self.metadata_keys();
        let expected = validation::recovery_identity(&self.config, &request, &keys)?;
        let mut candidates = self
            .list()
            .await?
            .into_iter()
            .filter(|row| keys.is_candidate(row.metadata.as_ref(), &expected));
        let Some(candidate) = candidates.next() else {
            return Ok(None);
        };
        if candidates.next().is_some()
            || !keys.matches_request(candidate.metadata.as_ref(), &expected)
        {
            return Err(self.failure(AdapterError::RecoveryConflict));
        }
        if !candidate.has_open_network() {
            return Err(Error::SandboxNetworkPolicyMismatch);
        }
        if keys.settings_conflict(&candidate)? {
            return Ok(Some(BackendSandbox {
                provider_ref: ProviderRef::new(candidate.id.into_string()),
                state: SandboxState::Failed,
            }));
        }
        self.sandbox(candidate, &keys, false).map(Some)
    }

    async fn list_managed_sandboxes(
        &self,
        deployment_id: String,
    ) -> Result<Vec<BackendManagedSandbox>> {
        validation::validate_deployment(&deployment_id)?;
        let keys = self.metadata_keys();
        self.list()
            .await?
            .into_iter()
            .filter(|row| {
                keys.text(row.metadata.as_ref(), "deployment") == Some(deployment_id.as_str())
            })
            .map(|row| {
                let metadata = row.metadata.as_ref();
                let lifetime = keys.lifetime(metadata);
                let state = self.result(mapping::state(
                    &row,
                    lifetime,
                    self.clock.as_ref(),
                    keys.settings_conflict(&row)?,
                ))?;
                Ok(BackendManagedSandbox {
                    provider_ref: ProviderRef::new(row.id.into_string()),
                    state,
                    sandbox_id: keys
                        .text(metadata, "sandbox")
                        .and_then(|value| value.parse().ok()),
                    operation_id: keys
                        .text(metadata, "operation")
                        .and_then(|value| value.parse().ok()),
                    consumer: keys
                        .text(metadata, "consumer")
                        .and_then(SandboxConsumer::from_metadata),
                    lifetime,
                })
            })
            .collect()
    }

    async fn inspect_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        let id = self.instance_id(&provider_ref)?;
        let instance = self.result(self.control.inspect(&id).await)?;
        let keys = self.metadata_keys();
        let settings_conflict = keys.settings_conflict(&instance)?;
        self.sandbox(instance, &keys, settings_conflict)
    }

    async fn destroy_sandbox(&self, provider_ref: ProviderRef) -> Result<()> {
        let id = self.instance_id(&provider_ref)?;
        self.result(self.control.delete(DeleteTarget::Instance(&id)).await)
    }
}

impl Agent37SandboxBackend {
    async fn list(&self) -> Result<Vec<Instance>> {
        match self.control.list().await {
            Err(AdapterError::NotFound) => Err(self.failure(AdapterError::Unavailable)),
            result => self.result(result),
        }
    }

    /// Validates a provider reference before it enters a control route.
    pub(super) fn instance_id(&self, provider_ref: &ProviderRef) -> Result<InstanceId> {
        self.result(InstanceId::try_from(provider_ref.as_str().to_owned()))
    }

    /// Uses the deployment's metadata prefix for reads and writes.
    pub(super) fn metadata_keys(&self) -> MetadataKeys<'_> {
        MetadataKeys::new(self.config.runtime_conventions().metadata_key_prefix())
    }

    fn sandbox(
        &self,
        instance: Instance,
        keys: &MetadataKeys<'_>,
        settings_conflict: bool,
    ) -> Result<BackendSandbox> {
        let lifetime = keys.lifetime(instance.metadata.as_ref());
        let state = self.result(mapping::state(
            &instance,
            lifetime,
            self.clock.as_ref(),
            settings_conflict,
        ))?;
        Ok(BackendSandbox {
            provider_ref: ProviderRef::new(instance.id.into_string()),
            state,
        })
    }

    /// Converts an adapter result to the shared sandbox result.
    pub(super) fn result<T>(&self, result: AdapterResult<T>) -> Result<T> {
        match result {
            Ok(value) => Ok(value),
            Err(error) => Err(self.failure(error)),
        }
    }

    /// Maps an adapter failure to a shared sandbox error.
    pub(super) fn failure(&self, error: AdapterError) -> Error {
        match error {
            AdapterError::Unavailable => Error::BackendUnavailable {
                backend_id: self.backend_id().to_owned(),
            },
            AdapterError::NotFound => Error::NotFound {
                resource: ResourceKind::Sandbox,
            },
            AdapterError::StartRefused { refusal } => Error::SandboxStartRefused {
                backend_id: self.backend_id().to_owned(),
                refusal,
            },
            AdapterError::RuntimeStateConflict { state } => Error::SandboxStateConflict { state },
            AdapterError::OneShotExpired => Error::SandboxStateConflict {
                state: SandboxState::Destroying,
            },
            error => Error::internal_with(error, "Agent37 sandbox"),
        }
    }
}

fn not_sent(source: Error) -> Error {
    Error::SandboxCreateNotSent {
        source: Box::new(source),
    }
}

fn matches_settings(expected: &CreateInstance, instance: &Instance) -> bool {
    instance.settings == expected.settings && instance.public_ports.is_empty()
}
