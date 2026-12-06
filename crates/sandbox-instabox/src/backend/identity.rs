//! Durable create identity in InstaBox machine metadata.

use sandbox_interface::{
    BackendCreateSandboxRequest, Error, ResourceKind, Result, SandboxConsumer, SandboxLifetime,
};

use crate::{control::machine::MachineMetadata, size::InstaboxSize};

use super::validation::one_shot_seconds;

pub(super) const DEPLOYMENT: &str = "sandbox.deployment";
pub(super) const OPERATION: &str = "sandbox.operation";
pub(super) const SANDBOX: &str = "sandbox.id";
pub(super) const CONSUMER: &str = "sandbox.consumer";
const LIFETIME: &str = "sandbox.lifetime";
const TTL: &str = "sandbox.ttl";
/// Label for the size sent with the create or inherited from a snapshot.
pub(super) const SIZE: &str = "sandbox.size";

/// Refuses browser sandboxes as sources for snapshot preparation and capture.
pub(super) fn require_snapshot_consumer(labels: &MachineMetadata) -> Result<()> {
    if labels
        .get(CONSUMER)
        .and_then(|value| SandboxConsumer::from_metadata(value))
        == Some(SandboxConsumer::Browser)
    {
        return Err(Error::RuntimeConsumerRequired {
            resource: ResourceKind::Snapshot,
            consumer: SandboxConsumer::Browser,
        });
    }
    Ok(())
}

/// Create identity derived from the original request and backend ID.
pub(super) struct CreateIdentity<'a> {
    /// Provider name derived from the operation ID.
    pub(super) name: String,
    /// Saved snapshot selected by the request, if any.
    pub(super) snapshot_id: Option<&'a str>,
    /// How the create selects CPU and memory.
    pub(super) size: CreateSize,
    /// Lifetime recorded in the create labels.
    pub(super) lifetime: SandboxLifetime,
    /// Exact-match labels other than the lifetime labels.
    pub(super) metadata: MachineMetadata,
}

/// Size selection independent of the configured profile size.
#[derive(Clone, Copy)]
pub(super) enum CreateSize {
    /// Use the configured size on create and the recorded size on recovery.
    Profile,
    /// Use the requested provider size.
    Explicit(InstaboxSize),
    /// Inherit the saved snapshot's size.
    Snapshot,
}

/// Builds exact-match labels other than the lifetime labels.
pub(super) fn labels(
    request: &BackendCreateSandboxRequest,
    backend_id: &str,
    size: CreateSize,
) -> MachineMetadata {
    let (requested_size, recorded_size) = match size {
        CreateSize::Profile => ("profile".to_owned(), None),
        CreateSize::Explicit(size) => {
            let label = size.provider_name();
            (format!("provider:{label}"), Some(label))
        }
        CreateSize::Snapshot => ("profile".to_owned(), Some("snapshot".to_owned())),
    };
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
        ("sandbox.requested-size".to_owned(), requested_size),
        ("sandbox.network".to_owned(), "open".to_owned()),
        (
            "sandbox.from".to_owned(),
            request.snapshot_provider_ref.as_ref().map_or_else(
                || "none".to_owned(),
                |reference| format!("snapshot:{}", reference.as_str()),
            ),
        ),
    ]);
    if let Some(label) = recorded_size {
        labels.insert(SIZE.to_owned(), label);
    }
    labels
}

/// Records the lifetime kind and validated maximum on create.
pub(super) fn record_lifetime(
    labels: &mut MachineMetadata,
    lifetime: SandboxLifetime,
    ttl: Option<u32>,
) {
    labels.insert(LIFETIME.to_owned(), lifetime.metadata_kind().to_owned());
    if let Some(seconds) = ttl {
        labels.insert(TTL.to_owned(), seconds.to_string());
    }
}

/// The lifetime a machine's labels declare.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum MachineLifetime {
    /// The labels describe a supported lifetime.
    Complete(SandboxLifetime),
    /// The one-shot label has no valid maximum lifetime.
    IncompleteOneShot,
    /// The labels give no recognized, complete lifetime or one-shot declaration.
    Unknown,
}

impl MachineLifetime {
    /// Checks whether the labels describe an idle auto-pause lifetime.
    pub(super) fn is_idle_auto_pause(self) -> bool {
        self == Self::Complete(SandboxLifetime::IdleAutoPause)
    }
}

/// Parses and validates the machine lifetime labels.
pub(super) fn lifetime(labels: &MachineMetadata) -> MachineLifetime {
    let Some(kind) = labels.get(LIFETIME) else {
        return MachineLifetime::Unknown;
    };
    match SandboxLifetime::from_metadata(kind, labels.get(TTL).map(String::as_str)) {
        Some(lifetime) if one_shot_seconds(lifetime).is_ok() => MachineLifetime::Complete(lifetime),
        _ if kind == "one_shot" => MachineLifetime::IncompleteOneShot,
        _ => MachineLifetime::Unknown,
    }
}
