//! Durable request metadata and exact provider correlation.

use std::collections::BTreeMap;

use sandbox_interface::{
    BackendCreateSandboxRequest, Error, ResourceUnit, Result, SandboxLifetime, SandboxSizeSelection,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    control::{Instance, InstanceSettings, Metadata},
    runtime_conventions::MAX_IDLE_SECONDS,
};

const SETTINGS_DIGEST_VERSION: &str = "v1:";

pub(super) struct MetadataKeys<'a>(&'a str);

impl<'a> MetadataKeys<'a> {
    pub(super) fn new(prefix: &'a str) -> Self {
        Self(prefix)
    }

    pub(super) fn key(&self, suffix: &str) -> String {
        format!("{}_{suffix}", self.0)
    }

    pub(super) fn text<'b>(&self, metadata: Option<&'b Metadata>, suffix: &str) -> Option<&'b str> {
        metadata?.get(&self.key(suffix))?.as_str()
    }

    pub(super) fn lifetime(&self, metadata: Option<&Metadata>) -> Option<SandboxLifetime> {
        let metadata = metadata?;
        let kind = self.text(Some(metadata), "lifetime")?;
        let seconds = match metadata.get(&self.key("one_shot_seconds")) {
            Some(value) => Some(value.as_str()?),
            None => None,
        };
        let lifetime = SandboxLifetime::from_metadata(kind, seconds)?;
        if let SandboxLifetime::OneShot { max_lifetime } = lifetime
            && max_lifetime.as_secs() > u64::from(MAX_IDLE_SECONDS)
        {
            return None;
        }
        Some(lifetime)
    }

    /// Records resolved settings alongside the independent request identity.
    pub(super) fn create(
        &self,
        request: &BackendCreateSandboxRequest,
        backend_id: &str,
        one_shot_seconds: Option<u32>,
        settings: &InstanceSettings,
    ) -> Result<Metadata> {
        let mut metadata = self.request_identity(request, backend_id, one_shot_seconds);
        metadata.0.insert(
            self.key("settings"),
            Value::String(settings_fingerprint(settings)?),
        );
        Ok(metadata)
    }

    /// Builds the metadata fields that identify the original caller request.
    pub(super) fn request_identity(
        &self,
        request: &BackendCreateSandboxRequest,
        backend_id: &str,
        one_shot_seconds: Option<u32>,
    ) -> Metadata {
        let operation = request.operation_id.to_string();
        let correlation = format!("{backend_id}:{operation}");
        let mut metadata: BTreeMap<_, _> = [
            ("deployment", request.deployment_id.clone()),
            ("workspace", request.owner.workspace_id.to_string()),
            (
                "agent",
                request
                    .owner
                    .agent_id
                    .map_or_else(|| "none".to_owned(), |id| id.to_string()),
            ),
            ("consumer", request.consumer.as_str().to_owned()),
            ("profile", request.profile.clone()),
            ("size", size_selection(request.size.as_ref())),
            ("network", "open".to_owned()),
            (
                "snapshot",
                request
                    .snapshot_provider_ref
                    .as_ref()
                    .map_or("none", |reference| reference.as_str())
                    .to_owned(),
            ),
            ("sandbox", request.sandbox_id.to_string()),
            ("operation", operation),
            ("correlation", correlation),
            ("lifetime", request.lifetime.metadata_kind().to_owned()),
        ]
        .into_iter()
        .map(|(suffix, value)| (self.key(suffix), Value::String(value)))
        .collect();
        if let Some(seconds) = one_shot_seconds {
            metadata.insert(
                self.key("one_shot_seconds"),
                Value::String(seconds.to_string()),
            );
        }
        Metadata(metadata)
    }

    pub(super) fn is_candidate(&self, metadata: Option<&Metadata>, expected: &Metadata) -> bool {
        ["operation", "correlation", "sandbox"]
            .into_iter()
            .any(|suffix| {
                self.text(metadata, suffix)
                    .is_some_and(|value| self.text(Some(expected), suffix) == Some(value))
            })
    }

    /// Requires exact request metadata and a recognized digest of the create settings.
    pub(super) fn matches_request(&self, metadata: Option<&Metadata>, expected: &Metadata) -> bool {
        let Some(metadata) = metadata else {
            return false;
        };
        metadata.0.len() == expected.0.len() + 1
            && self
                .text(Some(metadata), "settings")
                .is_some_and(valid_settings_digest)
            && expected
                .0
                .iter()
                .all(|(key, value)| metadata.get(key) == Some(value))
    }

    pub(super) fn settings_conflict(&self, instance: &Instance) -> Result<bool> {
        let metadata = instance.metadata.as_ref();
        if self.text(metadata, "network") == Some("open") && !instance.has_open_network() {
            return Ok(true);
        }
        let Some(expected) = self.text(metadata, "settings") else {
            return Ok(false);
        };
        Ok(!instance.public_ports.is_empty()
            || settings_fingerprint(&instance.settings)? != expected)
    }
}

/// Binds reads to the settings at create time, even after a profile changes.
fn settings_fingerprint(settings: &InstanceSettings) -> Result<String> {
    let bytes = match serde_json::to_vec(settings) {
        Ok(bytes) => bytes,
        Err(_) => {
            return Err(Error::internal_message(
                "Agent37 settings are not serializable",
            ));
        }
    };
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut digest = String::from(SETTINGS_DIGEST_VERSION);
    for byte in Sha256::digest(bytes) {
        digest.push(char::from(HEX[usize::from(byte >> 4)]));
        digest.push(char::from(HEX[usize::from(byte & 15)]));
    }
    Ok(digest)
}

fn valid_settings_digest(value: &str) -> bool {
    value
        .strip_prefix(SETTINGS_DIGEST_VERSION)
        .is_some_and(|digest| {
            digest.len() == 64
                && digest
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        })
}

fn size_selection(selection: Option<&SandboxSizeSelection>) -> String {
    match selection {
        None => "profile".to_owned(),
        Some(SandboxSizeSelection::ProviderSize(name)) => format!("provider:{name}"),
        Some(SandboxSizeSelection::Resources(resources)) => format!(
            "resources:{}:{}:{}:{}:{}",
            resources.vcpus,
            resources.memory.amount,
            unit(resources.memory.unit),
            resources.disk.amount,
            unit(resources.disk.unit),
        ),
    }
}

fn unit(unit: ResourceUnit) -> &'static str {
    match unit {
        ResourceUnit::Bytes => "bytes",
        ResourceUnit::Megabytes => "mb",
        ResourceUnit::Gigabytes => "gb",
        ResourceUnit::Mebibytes => "mib",
        ResourceUnit::Gibibytes => "gib",
    }
}
