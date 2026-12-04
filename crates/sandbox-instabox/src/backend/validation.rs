//! Local validation shared by create and recover-only reconciliation.

use sandbox_interface::{
    BackendCreateSandboxRequest, Error, ResourceKind, Result, SandboxConsumer, SandboxLifetime,
    SandboxNetworkPolicy, SandboxSizeSelection,
};

use crate::{
    config::{InstaboxAdapterConfig, InstaboxProfile, canonical},
    control::creation::{CreateMachineRequest, MachineSource},
    error::Error as AdapterError,
    size::InstaboxSize,
    transport::identifiers::valid_snapshot_id,
};

use super::identity::{self, CreateIdentity, CreateSize};

const MIN_ONE_SHOT_SECONDS: u64 = 60;
const MAX_ONE_SHOT_SECONDS: u64 = 86_400;

/// Builds the validated request to send to the provider.
pub(super) fn create(
    config: &InstaboxAdapterConfig,
    request: &BackendCreateSandboxRequest,
) -> Result<CreateMachineRequest> {
    let (profile, delete_after_seconds, identity) = validate_create(config, request)?;
    let CreateIdentity {
        name,
        snapshot_id,
        size,
        lifetime,
        mut metadata,
    } = identity;
    identity::record_lifetime(&mut metadata, lifetime, delete_after_seconds);
    let size = match size {
        CreateSize::Profile => {
            metadata.insert(identity::SIZE.to_owned(), profile.size.provider_name());
            Some(profile.size)
        }
        CreateSize::Explicit(size) => Some(size),
        CreateSize::Snapshot => None,
    };
    let conventions = config.runtime_conventions();
    let source = match snapshot_id {
        Some(id) => MachineSource::Snapshot(id.to_owned()),
        None => MachineSource::Template(conventions.template_selector()),
    };
    Ok(CreateMachineRequest {
        operation_id: request.operation_id,
        name,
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

/// Validates recovery and returns the request identity for provider reads.
pub(super) fn recover<'a>(
    config: &InstaboxAdapterConfig,
    request: &'a BackendCreateSandboxRequest,
) -> Result<CreateIdentity<'a>> {
    let (_, _, identity) = validate_create(config, request)?;
    Ok(identity)
}

fn validate_create<'config, 'request>(
    config: &'config InstaboxAdapterConfig,
    request: &'request BackendCreateSandboxRequest,
) -> Result<(
    &'config InstaboxProfile,
    Option<u32>,
    CreateIdentity<'request>,
)> {
    if request.network != SandboxNetworkPolicy::Open {
        return Err(Error::UnsupportedNetworkPolicy {
            policy: request.network.clone(),
        });
    }
    let delete_after_seconds = one_shot_seconds(request.lifetime)?;
    let profile = config
        .profile(&request.profile)
        .ok_or(Error::UnknownProfile)?;
    let identity = create_identity(request, config.backend_id())?;
    Ok((profile, delete_after_seconds, identity))
}

fn create_identity<'a>(
    request: &'a BackendCreateSandboxRequest,
    backend_id: &str,
) -> Result<CreateIdentity<'a>> {
    let selected_size = request.size.as_ref().map(select_size).transpose()?;
    deployment_id(&request.deployment_id)?;
    let snapshot_id = match request.snapshot_provider_ref.as_ref() {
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
            Some(reference.as_str())
        }
        None => None,
    };
    let size = match (selected_size, snapshot_id) {
        (Some(size), _) => CreateSize::Explicit(size),
        (None, Some(_)) => CreateSize::Snapshot,
        (None, None) => CreateSize::Profile,
    };
    Ok(CreateIdentity {
        name: format!("sandbox-{}", request.operation_id),
        snapshot_id,
        size,
        lifetime: request.lifetime,
        metadata: identity::labels(request, backend_id, size),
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
