//! Local validation shared by create and recover-only reconciliation.

use sandbox_interface::{
    BackendCreateSandboxRequest, Error, ResourceKind, Result, SandboxConsumer, SandboxLifetime,
    SandboxNetworkPolicy, SandboxSizeSelection,
};

use crate::{
    config::{InstaboxAdapterConfig, canonical},
    control::creation::{CreateMachineRequest, MachineSource},
    error::Error as AdapterError,
    size::InstaboxSize,
    transport::identifiers::valid_snapshot_id,
};

use super::identity;

const MIN_ONE_SHOT_SECONDS: u64 = 60;
const MAX_ONE_SHOT_SECONDS: u64 = 86_400;

pub(super) fn create(
    config: &InstaboxAdapterConfig,
    request: &BackendCreateSandboxRequest,
) -> Result<CreateMachineRequest> {
    if request.network != SandboxNetworkPolicy::Open {
        return Err(Error::UnsupportedNetworkPolicy {
            policy: request.network.clone(),
        });
    }
    let delete_after_seconds = one_shot_seconds(request.lifetime)?;
    let profile = config
        .profile(&request.profile)
        .ok_or(Error::UnknownProfile)?;
    let selected_size = request.size.as_ref().map(select_size).transpose()?;
    deployment_id(&request.deployment_id)?;
    let conventions = config.runtime_conventions();
    let (source, size) = match request.snapshot_provider_ref.as_ref() {
        Some(reference) => {
            if request.consumer == SandboxConsumer::Browser {
                return Err(Error::RuntimeConsumerRequired {
                    resource: ResourceKind::Snapshot,
                    consumer: request.consumer,
                });
            }
            if !valid_snapshot_id(reference.as_str()) {
                return Err(Error::internal_with(
                    AdapterError::InvalidSnapshotId,
                    "InstaBox create source",
                ));
            }
            (
                MachineSource::Snapshot(reference.as_str().to_owned()),
                selected_size,
            )
        }
        None => (
            MachineSource::Template(conventions.template_selector()),
            selected_size.or(Some(profile.size)),
        ),
    };
    let metadata = identity::labels(
        request,
        config.backend_id(),
        &source,
        selected_size,
        size,
        delete_after_seconds,
    );
    Ok(CreateMachineRequest {
        operation_id: request.operation_id,
        name: format!("sandbox-{}", request.operation_id),
        source,
        size,
        auto_suspend_after_seconds: if delete_after_seconds.is_some() {
            0
        } else {
            conventions.idle_timeout_seconds()
        },
        delete_after_seconds,
        metadata,
    })
}

pub(super) fn deployment_id(id: &str) -> Result<()> {
    if !canonical(id) || id.len() > 256 {
        return Err(Error::internal_with(
            AdapterError::InvalidDeploymentId,
            "InstaBox deployment identity",
        ));
    }
    Ok(())
}

pub(super) fn one_shot_seconds(lifetime: SandboxLifetime) -> Result<Option<u32>> {
    let SandboxLifetime::OneShot { max_lifetime } = lifetime else {
        return Ok(None);
    };
    let seconds = max_lifetime.as_secs();
    if max_lifetime.subsec_nanos() != 0
        || !(MIN_ONE_SHOT_SECONDS..=MAX_ONE_SHOT_SECONDS).contains(&seconds)
    {
        return Err(Error::InvalidSeconds {
            field: "max_lifetime",
            minimum: MIN_ONE_SHOT_SECONDS,
            maximum: MAX_ONE_SHOT_SECONDS,
        });
    }
    Ok(Some(seconds as u32))
}

fn select_size(selection: &SandboxSizeSelection) -> Result<InstaboxSize> {
    if let SandboxSizeSelection::ProviderSize(name) = selection
        && let Ok(size) = name.parse()
    {
        return Ok(size);
    }
    Err(Error::UnsupportedSizeSelection {
        selection: selection.clone(),
    })
}
