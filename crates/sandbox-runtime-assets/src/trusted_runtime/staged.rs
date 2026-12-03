//! Wire integrity checks for trusted staged file transfers.

use sandbox_interface::{BackendFileContent, FILE_TRANSFER_MAX_BYTES};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Maximum staged chunk size in either direction.
pub const CHUNK_BYTES: usize = 4 * 1024 * 1024;

/// The exact size and digest of bytes selected for upload.
#[derive(Clone, Serialize)]
pub struct StagedPayload {
    expected_size: usize,
    expected_digest: String,
}

impl StagedPayload {
    /// Describes the bytes the trusted helper must see before acting.
    pub fn new(bytes: &[u8]) -> Self {
        Self {
            expected_size: bytes.len(),
            expected_digest: digest(bytes),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadWire {
    version: u8,
    attempt: String,
    total_size: u64,
    sizes: Vec<usize>,
    digest: String,
}

/// A staged file range with a checked export header.
pub struct ReadResult {
    wire: ReadWire,
    selected: usize,
}

/// A staged export that cannot be accepted as an exact file read.
#[derive(Debug, Error)]
pub enum ReadError {
    /// The header or downloaded data failed its integrity checks.
    #[error("[sandbox-runtime-assets/staged] invalid staged file export")]
    InvalidExport,
}

impl ReadResult {
    /// Checks the wire header for the expected attempt, range, and chunk count.
    pub fn decode(
        stdout: &[u8],
        attempt: &str,
        offset: u64,
        maximum: usize,
    ) -> Result<Self, ReadError> {
        let Ok(wire) = serde_json::from_slice::<ReadWire>(stdout) else {
            return Err(ReadError::InvalidExport);
        };
        let selected = wire.total_size.saturating_sub(offset).min(maximum as u64) as usize;
        if wire.version != 1
            || wire.attempt != attempt
            || wire.total_size > FILE_TRANSFER_MAX_BYTES as u64
            || wire.sizes.len() != selected.div_ceil(CHUNK_BYTES)
        {
            return Err(ReadError::InvalidExport);
        }
        Ok(Self { wire, selected })
    }

    /// The number of bytes expected across all chunks.
    pub fn selected_bytes(&self) -> usize {
        self.selected
    }

    /// Checks each declared chunk length before the adapter downloads that chunk.
    pub fn chunk_lengths(&self) -> impl Iterator<Item = Result<usize, ReadError>> + '_ {
        self.wire.sizes.iter().enumerate().map(|(index, &length)| {
            let remaining = self.selected - index * CHUNK_BYTES;
            if length != remaining.min(CHUNK_BYTES) {
                return Err(ReadError::InvalidExport);
            }
            Ok(length)
        })
    }

    /// Checks the downloaded length and appends only a complete chunk.
    pub fn append_chunk(
        bytes: &mut Vec<u8>,
        chunk: Vec<u8>,
        length: usize,
    ) -> Result<(), ReadError> {
        if chunk.len() != length {
            return Err(ReadError::InvalidExport);
        }
        bytes.extend(chunk);
        Ok(())
    }

    /// Accepts the exported bytes only when length and digest agree.
    pub fn finish(&self, bytes: Vec<u8>) -> Result<BackendFileContent, ReadError> {
        if bytes.len() != self.selected || digest(&bytes) != self.wire.digest {
            return Err(ReadError::InvalidExport);
        }
        Ok(BackendFileContent {
            bytes,
            total_size: self.wire.total_size,
        })
    }
}

/// Lowercase hexadecimal SHA-256 digest used by staged helper requests.
pub fn digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut value = String::with_capacity(64);
    for byte in digest {
        value.push(char::from(HEX[usize::from(byte >> 4)]));
        value.push(char::from(HEX[usize::from(byte & 15)]));
    }
    value
}
