//! Sandbox lifecycle, recover-only identity checks, and managed inventory.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendCreateSandboxRequest, BackendManagedSandbox, BackendSandbox, Error, ProviderRef,
    ResourceKind, Result, SandboxConsumer, SandboxLifecycle, SandboxState,
};
use tokio::time::timeout;

use crate::{
    control::machine::{Machine, MachineMetadata},
    error::Error as AdapterError,
    transport::identifiers::{valid_machine_id, valid_snapshot_id},
};

use super::{
    configured::InstaboxSandboxBackend,
    identity::{self, CreateIdentity, CreateSize, MachineLifetime},
    mapping, spec_refusal, validation, wake,
};

const MANAGED_INVENTORY_BUDGET: Duration = Duration::from_secs(60);

#[async_trait]
impl SandboxLifecycle for InstaboxSandboxBackend {
    async fn create_sandbox(&self, request: BackendCreateSandboxRequest) -> Result<BackendSandbox> {
        let request = match validation::create(&self.config, &request) {
            Ok(request) => request,
            Err(source) => return Err(create_not_sent(source)),
        };
        let result = match self.control.create_machine(request.clone()).await {
            Err(AdapterError::SpecNotAllowed { status }) => Err(AdapterError::StartRefused {
                refusal: spec_refusal::classify(self, &request, status).await,
            }),
            Err(AdapterError::InvalidRequest) => {
                return Err(create_not_sent(Error::internal_with(
                    AdapterError::InvalidRequest,
                    "InstaBox create",
                )));
            }
            result => result,
        };
        let operation = mapping::control_result(
            result,
            self.config.backend_id(),
            Some(ResourceKind::Sandbox),
        )?;
        Ok(BackendSandbox {
            provider_ref: ProviderRef::new(operation.machine_id),
            state: SandboxState::Creating,
        })
    }

    async fn recover_sandbox_create(
        &self,
        request: BackendCreateSandboxRequest,
    ) -> Result<Option<BackendSandbox>> {
        let expected = validation::recover(&self.config, &request)?;
        let mut candidates = self
            .list_by_label(identity::OPERATION, request.operation_id.to_string())
            .await?;
        match self.control.get_machine(&expected.name).await {
            Ok(machine) => candidates.push(machine),
            Err(AdapterError::NotFound) => (),
            Err(error) => {
                return mapping::control_result(
                    Err(error),
                    self.config.backend_id(),
                    Some(ResourceKind::Sandbox),
                );
            }
        }
        let Some((machine, lifetime)) = reconcile(candidates, &expected, self.config.backend_id())?
        else {
            return Ok(None);
        };
        let state = self.machine_state(&machine, lifetime).await;
        Ok(Some(mapping::sandbox(machine, state)))
    }

    async fn list_managed_sandboxes(
        &self,
        deployment_id: String,
    ) -> Result<Vec<BackendManagedSandbox>> {
        let inventory = async {
            validation::deployment_id(&deployment_id)?;
            let machines = self
                .list_by_label(identity::DEPLOYMENT, deployment_id.clone())
                .await?;
            let mut rows = Vec::new();
            for machine in machines.into_iter().filter(|machine| {
                machine.metadata.get(identity::DEPLOYMENT) == Some(&deployment_id)
            }) {
                let lifetime = identity::lifetime(&machine.metadata);
                let state = self.machine_state(&machine, lifetime).await;
                rows.push(managed(machine, lifetime, state));
            }
            Ok(rows)
        };
        match timeout(MANAGED_INVENTORY_BUDGET, inventory).await {
            Ok(result) => result,
            Err(_) => Err(mapping::backend_unavailable(self.config.backend_id())),
        }
    }

    async fn inspect_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox> {
        let machine = self.read_machine(provider_ref.as_str()).await?;
        let lifetime = identity::lifetime(&machine.metadata);
        let state = self.machine_state(&machine, lifetime).await;
        Ok(mapping::sandbox(machine, state))
    }

    async fn destroy_sandbox(&self, provider_ref: ProviderRef) -> Result<()> {
        mapping::control_result(
            self.control.delete_machine(provider_ref.as_str()).await,
            self.config.backend_id(),
            Some(ResourceKind::Sandbox),
        )
    }
}

impl InstaboxSandboxBackend {
    /// Reports machine state using the provider's wake evidence when needed.
    pub(super) async fn machine_state(
        &self,
        machine: &Machine,
        lifetime: MachineLifetime,
    ) -> SandboxState {
        let now = self.clock.now();
        let wake = wake::read(self.control.as_ref(), machine, lifetime, false, now).await;
        mapping::sandbox_state_with_wake(machine, lifetime, wake, now)
    }

    /// Reads the exact machine ID before returning data used for a capability.
    pub(super) async fn read_machine(&self, id: &str) -> Result<Machine> {
        if !valid_machine_id(id) {
            return Err(Error::internal_with(
                AdapterError::InvalidRequest,
                "InstaBox machine read",
            ));
        }
        let machine = mapping::control_result(
            self.control.get_machine(id).await,
            self.config.backend_id(),
            Some(ResourceKind::Sandbox),
        )?;
        if machine.id != id {
            return Err(mapping::backend_unavailable(self.config.backend_id()));
        }
        Ok(machine)
    }

    async fn list_by_label(&self, label: &str, value: String) -> Result<Vec<Machine>> {
        let metadata = MachineMetadata::from([(label.to_owned(), value)]);
        mapping::control_result(
            self.control.list_machines(metadata).await,
            self.config.backend_id(),
            Some(ResourceKind::Sandbox),
        )
    }
}

fn create_not_sent(source: Error) -> Error {
    Error::SandboxCreateNotSent {
        source: Box::new(source),
    }
}

fn reconcile(
    mut candidates: Vec<Machine>,
    expected: &CreateIdentity<'_>,
    backend_id: &str,
) -> Result<Option<(Machine, MachineLifetime)>> {
    let Some(candidate) = candidates.pop() else {
        return Ok(None);
    };
    if candidates.iter().any(|machine| machine.id != candidate.id) {
        return Err(Error::internal_message(
            "multiple InstaBox machines matched one create",
        ));
    }
    let size_label = candidate.metadata.get(identity::SIZE);
    let mut consistent = true;
    for machine in &candidates {
        let lifetime = identity::lifetime(&machine.metadata);
        consistent &= matches_create_request(machine, lifetime, expected, backend_id)?;
        consistent &= machine.metadata.get(identity::SIZE) == size_label;
    }
    let lifetime = identity::lifetime(&candidate.metadata);
    consistent &= matches_create_request(&candidate, lifetime, expected, backend_id)?;
    if !consistent {
        return Err(Error::internal_message(
            "InstaBox recovery request identity conflicts",
        ));
    }
    Ok(Some((candidate, lifetime)))
}

fn matches_create_request(
    machine: &Machine,
    lifetime: MachineLifetime,
    expected: &CreateIdentity<'_>,
    backend_id: &str,
) -> Result<bool> {
    let CreateIdentity {
        name,
        snapshot_id,
        size,
        lifetime: expected_lifetime,
        metadata,
    } = expected;
    if machine.network_policy.is_some() {
        return Err(Error::SandboxNetworkPolicyMismatch);
    }
    let reported_snapshot = machine
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.id.as_str());
    if reported_snapshot.is_some_and(|id| !valid_snapshot_id(id)) {
        return Err(mapping::backend_unavailable(backend_id));
    }
    let size = match size {
        CreateSize::Profile => {
            let Some(size) = machine
                .metadata
                .get(identity::SIZE)
                .and_then(|label| label.parse().ok())
            else {
                return Ok(false);
            };
            Some(size)
        }
        CreateSize::Explicit(size) => Some(*size),
        CreateSize::Snapshot => None,
    };
    Ok(&machine.name == name
        && !machine.vault
        && lifetime == MachineLifetime::Complete(*expected_lifetime)
        && metadata
            .iter()
            .all(|(key, value)| machine.metadata.get(key) == Some(value))
        && reported_snapshot == *snapshot_id
        && size.is_none_or(|size| {
            machine.spec.vcpus == size.vcpus() && machine.spec.mem_mib == size.mem_mib()
        })
        && mapping::has_lifetime_evidence(machine, lifetime))
}

fn managed(
    machine: Machine,
    lifetime: MachineLifetime,
    state: SandboxState,
) -> BackendManagedSandbox {
    let metadata = &machine.metadata;
    BackendManagedSandbox {
        provider_ref: ProviderRef::new(machine.id),
        state,
        sandbox_id: metadata
            .get(identity::SANDBOX)
            .and_then(|id| id.parse().ok()),
        operation_id: metadata
            .get(identity::OPERATION)
            .and_then(|id| id.parse().ok()),
        consumer: metadata
            .get(identity::CONSUMER)
            .and_then(|value| SandboxConsumer::from_metadata(value)),
        lifetime: match lifetime {
            MachineLifetime::Complete(lifetime) => Some(lifetime),
            MachineLifetime::IncompleteOneShot | MachineLifetime::Unknown => None,
        },
    }
}

#[cfg(test)]
#[path = "_tests_/inventory_budget_tests.rs"]
mod inventory_budget_tests;
