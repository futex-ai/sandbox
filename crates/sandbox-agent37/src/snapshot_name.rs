//! Digest-named workspace templates and revision-one references.

use sandbox_interface::ProviderRef;
use sha2::{Digest, Sha256};

use crate::{
    config::Agent37AdapterConfig,
    error::{Error, Result},
    transport::InstanceId,
};

const DIGEST_BYTES: usize = 16;
const REVISION_PIN: &str = "@1";

/// A bare template name in the adapter's snapshot namespace.
pub(crate) struct SnapshotName(String);

impl SnapshotName {
    /// Hashes version 1 of the identity encoding, with big-endian byte lengths.
    pub(crate) fn derive(
        config: &Agent37AdapterConfig,
        source: &InstanceId,
        correlation: &str,
    ) -> Self {
        let mut digest = Sha256::new();
        digest.update(b"sandbox-snapshot\x01");
        for value in [config.backend_id(), source.as_str(), correlation] {
            digest.update((value.len() as u64).to_be_bytes());
            digest.update(value.as_bytes());
        }

        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut name = config
            .runtime_conventions()
            .snapshot_name_prefix()
            .to_owned();
        for &byte in &digest.finalize()[..DIGEST_BYTES] {
            name.push(char::from(HEX[usize::from(byte >> 4)]));
            name.push(char::from(HEX[usize::from(byte & 15)]));
        }
        Self(name)
    }

    /// Validates the configured prefix, the digest, and the exact revision pin.
    pub(crate) fn from_ref(
        config: &Agent37AdapterConfig,
        provider_ref: &ProviderRef,
    ) -> Result<Self> {
        let prefix = config.runtime_conventions().snapshot_name_prefix();
        let Some(name) = provider_ref.as_str().strip_suffix(REVISION_PIN) else {
            return Err(Error::InvalidSnapshotRef);
        };
        let Some(digest) = name.strip_prefix(prefix) else {
            return Err(Error::InvalidSnapshotRef);
        };
        if digest.len() != 2 * DIGEST_BYTES
            || !digest
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(Error::InvalidSnapshotRef);
        }
        Ok(Self(name.to_owned()))
    }

    /// Returns the validated bare name for template routes.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the pinned template identity for the sandbox interface.
    pub(crate) fn provider_ref(&self) -> ProviderRef {
        ProviderRef::new(format!("{}{REVISION_PIN}", self.0))
    }
}
