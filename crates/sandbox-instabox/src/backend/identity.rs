//! Durable create identity in InstaBox machine metadata.

use sandbox_interface::{BackendCreateSandboxRequest, SandboxLifetime};

use crate::{
    control::{creation::MachineSource, machine::MachineMetadata},
    size::InstaboxSize,
};

use super::validation::one_shot_seconds;

pub(super) const DEPLOYMENT: &str = "sandbox.deployment";
pub(super) const OPERATION: &str = "sandbox.operation";
pub(super) const SANDBOX: &str = "sandbox.id";
pub(super) const CONSUMER: &str = "sandbox.consumer";
const LIFETIME: &str = "sandbox.lifetime";
pub(super) const TTL: &str = "sandbox.ttl";

pub(super) fn labels(
    request: &BackendCreateSandboxRequest,
    backend_id: &str,
    source: &MachineSource,
    selected_size: Option<InstaboxSize>,
    sent_size: Option<InstaboxSize>,
    ttl: Option<u32>,
) -> MachineMetadata {
    let mut labels = MachineMetadata::from([
        ("sandbox.version".to_owned(), "1".to_owned()),
        ("sandbox.backend".to_owned(), backend_id.to_owned()),
        (DEPLOYMENT.to_owned(), request.deployment_id.clone()),
        (OPERATION.to_owned(), request.operation_id.to_string()),
        (SANDBOX.to_owned(), request.sandbox_id.to_string()),
        (
            "sandbox.workspace".to_owned(),
            request.owner.workspace_id.to_string(),
        ),
        (
            "sandbox.agent".to_owned(),
            request
                .owner
                .agent_id
                .map_or_else(|| "none".to_owned(), |id| id.to_string()),
        ),
        (CONSUMER.to_owned(), request.consumer.as_str().to_owned()),
        ("sandbox.profile".to_owned(), request.profile.clone()),
        (
            "sandbox.requested-size".to_owned(),
            selected_size.map_or_else(
                || "profile".to_owned(),
                |size| format!("provider:{}", size.provider_name()),
            ),
        ),
        (
            "sandbox.size".to_owned(),
            sent_size.map_or_else(|| "snapshot".to_owned(), InstaboxSize::provider_name),
        ),
        ("sandbox.network".to_owned(), "open".to_owned()),
        (
            LIFETIME.to_owned(),
            request.lifetime.metadata_kind().to_owned(),
        ),
        (
            "sandbox.from".to_owned(),
            match source {
                MachineSource::Template(_) => "none".to_owned(),
                MachineSource::Snapshot(id) => format!("snapshot:{id}"),
            },
        ),
    ]);
    if let Some(seconds) = ttl {
        labels.insert(TTL.to_owned(), seconds.to_string());
    }
    labels
}

pub(super) fn lifetime(labels: &MachineMetadata) -> Option<SandboxLifetime> {
    let lifetime =
        SandboxLifetime::from_metadata(labels.get(LIFETIME)?, labels.get(TTL).map(String::as_str))?;
    one_shot_seconds(lifetime).ok()?;
    Some(lifetime)
}
