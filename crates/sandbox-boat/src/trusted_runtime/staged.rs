//! Payload integrity for native staged uploads and exports.

use sandbox_interface::{BackendFileContent, FILE_TRANSFER_MAX_BYTES};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

use super::attempt::Attempt;

/// Maximum native chunk size in either direction.
pub(crate) const CHUNK_BYTES: usize = 4 * 1024 * 1024;

/// The exact size and digest of bytes selected for upload.
#[derive(Clone, Serialize)]
pub(crate) struct StagedPayload {
    expected_size: usize,
    expected_digest: String,
}

impl StagedPayload {
    pub(crate) fn new(bytes: &[u8]) -> Self {
        Self {
            expected_size: bytes.len(),
            expected_digest: digest(bytes),
        }
    }
}

/// The trusted export header for a staged range.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadResult {
    version: u8,
    attempt: String,
    total_size: u64,
    sizes: Vec<usize>,
    digest: String,
}

/// Downloads the declared range and verifies its attempt, lengths, and digest.
pub(crate) async fn read_verified_chunks(
    attempt: &Attempt,
    result: ReadResult,
    offset: u64,
    maximum: usize,
) -> Result<BackendFileContent> {
    let selected = result.total_size.saturating_sub(offset).min(maximum as u64) as usize;
    if result.version != 1
        || result.attempt != attempt.id
        || result.total_size > FILE_TRANSFER_MAX_BYTES as u64
        || result.sizes.len() != selected.div_ceil(CHUNK_BYTES)
    {
        return Err(Error::InvalidResponse);
    }
    let mut bytes = Vec::with_capacity(selected);
    for (index, length) in result.sizes.into_iter().enumerate() {
        if length != (selected - bytes.len()).min(CHUNK_BYTES) {
            return Err(Error::InvalidResponse);
        }
        let chunk = attempt
            .api
            .download(
                &attempt.sandbox,
                attempt.path(&format!("chunk-{index}")),
                attempt.remaining()?,
            )
            .await?;
        if chunk.len() != length {
            return Err(Error::InvalidResponse);
        }
        bytes.extend(chunk);
    }
    if bytes.len() != selected || digest(&bytes) != result.digest {
        return Err(Error::InvalidResponse);
    }
    Ok(BackendFileContent {
        bytes,
        total_size: result.total_size,
    })
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut value = String::with_capacity(64);
    for byte in digest {
        value.push(char::from(HEX[usize::from(byte >> 4)]));
        value.push(char::from(HEX[usize::from(byte & 15)]));
    }
    value
}
