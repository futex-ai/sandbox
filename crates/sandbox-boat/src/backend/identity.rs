//! Exact durable create identity preserved in provider labels.

use sandbox_interface::{BackendCreateSandboxRequest, SandboxLifetime, SandboxSizeSelection};
use sha2::{Digest, Sha256};

use crate::{
    control::types::BoatLabels, runtime_conventions::valid_ttl_seconds,
    transport::request::shared_snapshot_reference,
};

pub(super) const DEPLOYMENT: &str = "sandbox.deployment";
pub(super) const OPERATION: &str = "sandbox.operation";
pub(super) const SANDBOX: &str = "sandbox.id";
pub(super) const CONSUMER: &str = "sandbox.consumer";
pub(super) const LIFETIME: &str = "sandbox.lifetime";
pub(super) const TTL: &str = "sandbox.ttl";
pub(super) const NETWORK: &str = "sandbox.network";

pub(super) fn labels(
    request: &BackendCreateSandboxRequest,
    backend: &str,
    size: &str,
    ttl: u32,
) -> BoatLabels {
    let mut labels = BoatLabels::from([
        ("sandbox.version".to_owned(), "1".to_owned()),
        ("sandbox.backend".to_owned(), backend.to_owned()),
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
            requested_size(&request.size),
        ),
        ("sandbox.size".to_owned(), size.to_owned()),
        (NETWORK.to_owned(), "open".to_owned()),
        (
            LIFETIME.to_owned(),
            request.lifetime.metadata_kind().to_owned(),
        ),
        (
            "sandbox.from".to_owned(),
            request.snapshot_provider_ref.as_ref().map_or_else(
                || "none".to_owned(),
                |source| snapshot_source(source.as_str()),
            ),
        ),
    ]);
    if matches!(request.lifetime, SandboxLifetime::OneShot { .. }) {
        labels.insert(TTL.to_owned(), ttl.to_string());
    }
    labels
}

fn snapshot_source(source: &str) -> String {
    if !shared_snapshot_reference(source) {
        return format!("saved:{source}");
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut value = String::from("shared:sha256:");
    for byte in Sha256::digest(source.as_bytes()) {
        value.push(char::from(HEX[usize::from(byte >> 4)]));
        value.push(char::from(HEX[usize::from(byte & 15)]));
    }
    value
}

pub(super) fn lifetime(labels: &BoatLabels) -> Option<SandboxLifetime> {
    let lifetime =
        SandboxLifetime::from_metadata(labels.get(LIFETIME)?, labels.get(TTL).map(String::as_str))?;
    match lifetime {
        SandboxLifetime::IdleAutoPause => Some(lifetime),
        SandboxLifetime::OneShot { max_lifetime } => {
            valid_ttl_seconds(u32::try_from(max_lifetime.as_secs()).ok()?).then_some(lifetime)
        }
    }
}

fn requested_size(selection: &Option<SandboxSizeSelection>) -> String {
    match selection {
        None => "profile".to_owned(),
        Some(SandboxSizeSelection::ProviderSize(name)) => format!("provider:{name}"),
        Some(SandboxSizeSelection::Resources(resources)) => format!(
            "resources:{}:{}:{:?}:{}:{:?}",
            resources.vcpus,
            resources.memory.amount,
            resources.memory.unit,
            resources.disk.amount,
            resources.disk.unit
        ),
    }
}
