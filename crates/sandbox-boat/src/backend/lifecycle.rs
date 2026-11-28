//! One-mutation lifecycle and exact recover-only reconciliation.

use sandbox_interface::{
    BackendCreateSandboxRequest, BackendManagedSandbox, BackendSandbox, Error, ProviderRef,
    ResourceKind, Result, SandboxConsumer,
};

use crate::control::types::{BoatLabels, CreateIdentityCheck};

use super::{configured::BoatSandboxBackend, identity, mapping, validation};

pub(super) async fn create(
    backend: &BoatSandboxBackend,
    request: BackendCreateSandboxRequest,
) -> Result<BackendSandbox> {
    let request = match validation::create(backend, &request) {
        Ok(request) => request,
        Err(source) => {
            return Err(Error::SandboxCreateNotSent {
                source: Box::new(source),
            });
        }
    };
    let expected = request.snapshots.then(|| request.clone());
    let backend_id = backend.config.backend_id();
    let value = mapping::create_result(backend.control.create_sandbox(request).await, backend_id)?;
    let Some(expected) = expected else {
        return Ok(mapping::sandbox(value));
    };

    match backend.control.get_sandbox(&value.id).await {
        Ok(read)
            if read.id == value.id
                && expected.matches_sandbox(&read, CreateIdentityCheck::FollowUp) =>
        {
            Ok(mapping::sandbox(read))
        }
        _ => Err(mapping::backend_unavailable(backend_id)),
    }
}

pub(super) async fn recover(
    backend: &BoatSandboxBackend,
    request: BackendCreateSandboxRequest,
) -> Result<Option<BackendSandbox>> {
    let expected = validation::create(backend, &request)?;
    let candidates = mapping::control_result(
        backend
            .control
            .list_sandboxes(BoatLabels::from([(
                identity::OPERATION.to_owned(),
                request.operation_id.to_string(),
            )]))
            .await,
        backend.config.backend_id(),
        Some(ResourceKind::Sandbox),
    )?;
    let mut matches = candidates
        .into_iter()
        .filter(|row| {
            row.labels.get(identity::OPERATION) == Some(&request.operation_id.to_string())
        })
        .collect::<Vec<_>>();
    if matches.len() > 1 {
        return Err(Error::internal_message(
            "multiple Boat sandboxes matched one operation",
        ));
    }
    let Some(candidate) = matches.pop() else {
        return Ok(None);
    };
    if candidate.labels.get(identity::NETWORK) != expected.labels.get(identity::NETWORK) {
        return Err(Error::SandboxNetworkPolicyMismatch);
    }
    if !expected.matches_sandbox(&candidate, CreateIdentityCheck::Recovery) {
        return Err(Error::internal_message(
            "Boat recovery request identity conflicts",
        ));
    }
    Ok(Some(mapping::sandbox(candidate)))
}

pub(super) async fn managed(
    backend: &BoatSandboxBackend,
    deployment_id: String,
) -> Result<Vec<BackendManagedSandbox>> {
    let labels = BoatLabels::from([(identity::DEPLOYMENT.to_owned(), deployment_id.clone())]);
    let rows = mapping::control_result(
        backend.control.list_sandboxes(labels).await,
        backend.config.backend_id(),
        Some(ResourceKind::Sandbox),
    )?;
    Ok(rows
        .into_iter()
        .filter(|row| row.labels.get(identity::DEPLOYMENT) == Some(&deployment_id))
        .map(|row| {
            let lifetime = identity::lifetime(&row.labels);
            let state = mapping::sandbox_state(&row, lifetime);
            BackendManagedSandbox {
                provider_ref: ProviderRef::new(row.id),
                state,
                sandbox_id: row
                    .labels
                    .get(identity::SANDBOX)
                    .and_then(|value| value.parse().ok()),
                operation_id: row
                    .labels
                    .get(identity::OPERATION)
                    .and_then(|value| value.parse().ok()),
                consumer: row
                    .labels
                    .get(identity::CONSUMER)
                    .and_then(|value| SandboxConsumer::from_metadata(value)),
                lifetime,
            }
        })
        .collect())
}
