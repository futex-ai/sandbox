//! Local request validation before any provider access.

use sandbox_interface::{
    BackendCreateSandboxRequest, Error, ResourceKind, Result, SandboxConsumer, SandboxLifetime,
    SandboxNetworkPolicy, valid_sandbox_profile_name,
};

use crate::{
    catalogue,
    config::{Agent37AdapterConfig, canonical},
    control::{
        CreateInstance, InstanceSettings, LifetimeSettings, ManagedTokenOverrides, Metadata,
    },
    runtime_conventions::{MAX_IDLE_SECONDS, MIN_IDLE_SECONDS},
    snapshot_name::SnapshotName,
};

use super::identity::MetadataKeys;

pub(crate) const MANAGED_TOKEN_OVERRIDE: &str = "disabled";
const ONE_SHOT_AUTO_DELETE_SECONDS: u32 = 3600;
const DEPLOYMENT_ID_MAX_BYTES: usize = 256;

pub(super) fn create_instance(
    config: &Agent37AdapterConfig,
    request: &BackendCreateSandboxRequest,
    keys: &MetadataKeys<'_>,
) -> Result<CreateInstance> {
    let one_shot_seconds = validate_request(config, request)?;
    let profile = config
        .profile(&request.profile)
        .ok_or(Error::UnknownProfile)?;
    let resources =
        catalogue::select(profile, request.size.as_ref()).ok_or_else(|| match &request.size {
            Some(selection) => Error::UnsupportedSizeSelection {
                selection: selection.clone(),
            },
            None => Error::internal_message("Agent37 profile resources are invalid"),
        })?;
    let (idle_timeout_seconds, auto_delete_seconds) = match one_shot_seconds {
        Some(seconds) => (
            seconds.max(MIN_IDLE_SECONDS),
            Some(ONE_SHOT_AUTO_DELETE_SECONDS),
        ),
        None => (config.runtime_conventions().idle_timeout_seconds(), None),
    };

    let settings = InstanceSettings {
        template: request.snapshot_provider_ref.as_ref().map_or_else(
            || profile.template.clone(),
            |reference| reference.as_str().to_owned(),
        ),
        resources,
        instance_type: profile.instance_type,
        region: profile.region,
        mount_path: profile.mount_path.clone(),
        lifetime: LifetimeSettings {
            auto_sleep: true,
            idle_timeout_seconds,
            auto_delete_seconds,
        },
    };
    let metadata = keys.create(request, config.backend_id(), one_shot_seconds, &settings)?;
    Ok(CreateInstance {
        settings,
        metadata,
        env: ManagedTokenOverrides {
            managed: MANAGED_TOKEN_OVERRIDE,
            starter: MANAGED_TOKEN_OVERRIDE,
            legacy: MANAGED_TOKEN_OVERRIDE,
        },
    })
}

/// Validates recorded create inputs without resolving the profile.
pub(super) fn recovery_identity(
    config: &Agent37AdapterConfig,
    request: &BackendCreateSandboxRequest,
    keys: &MetadataKeys<'_>,
) -> Result<Metadata> {
    let one_shot_seconds = validate_request(config, request)?;
    if !valid_sandbox_profile_name(&request.profile) {
        return Err(Error::UnknownProfile);
    }
    if let Some(selection) = &request.size
        && !catalogue::supports_selection(selection)
    {
        return Err(Error::UnsupportedSizeSelection {
            selection: selection.clone(),
        });
    }
    Ok(keys.request_identity(request, config.backend_id(), one_shot_seconds))
}

fn validate_request(
    config: &Agent37AdapterConfig,
    request: &BackendCreateSandboxRequest,
) -> Result<Option<u32>> {
    validate_deployment(&request.deployment_id)?;
    if request.network != SandboxNetworkPolicy::Open {
        return Err(Error::UnsupportedNetworkPolicy {
            policy: request.network.clone(),
        });
    }
    if let Some(reference) = &request.snapshot_provider_ref {
        if request.consumer == SandboxConsumer::Browser {
            return Err(Error::RuntimeConsumerRequired {
                resource: ResourceKind::Snapshot,
                consumer: request.consumer,
            });
        }
        if let Err(error) = SnapshotName::from_ref(config, reference) {
            return Err(Error::internal_with(error, "Agent37 create request"));
        }
    }
    one_shot_seconds(request.lifetime)
}

pub(super) fn validate_deployment(deployment: &str) -> Result<()> {
    if !canonical(deployment) || deployment.len() > DEPLOYMENT_ID_MAX_BYTES {
        return Err(Error::InvalidLength {
            field: "deployment_id",
            minimum: 1,
            maximum: DEPLOYMENT_ID_MAX_BYTES,
        });
    }
    Ok(())
}

fn one_shot_seconds(lifetime: SandboxLifetime) -> Result<Option<u32>> {
    match lifetime.one_shot_timeout_seconds() {
        Ok(seconds) if seconds.is_none_or(|seconds| seconds <= MAX_IDLE_SECONDS) => Ok(seconds),
        _ => Err(Error::InvalidSeconds {
            field: "max_lifetime",
            minimum: 1,
            maximum: u64::from(MAX_IDLE_SECONDS),
        }),
    }
}
