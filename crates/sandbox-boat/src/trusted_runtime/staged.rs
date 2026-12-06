//! Boat transport for verified file exports.

use sandbox_interface::BackendFileContent;
use sandbox_runtime_assets::trusted_runtime::staged::{ReadError, ReadResult};

use crate::error::{Error, Result};

use super::attempt::Attempt;

impl From<ReadError> for Error {
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::InvalidExport => Self::InvalidResponse,
        }
    }
}

/// Downloads the declared range and verifies its attempt, lengths, and digest.
pub(crate) async fn read_verified_chunks(
    attempt: &Attempt,
    stdout: &str,
    offset: u64,
    maximum: usize,
) -> Result<BackendFileContent> {
    let result = ReadResult::decode(stdout.as_bytes(), &attempt.id, offset, maximum)?;
    let mut bytes = Vec::with_capacity(result.selected_bytes());
    for (index, length) in result.chunk_lengths().enumerate() {
        let length = length?;
        let chunk = attempt
            .api
            .download(
                &attempt.sandbox,
                attempt.path(&format!("chunk-{index}")),
                attempt.remaining()?,
            )
            .await?;
        ReadResult::append_chunk(&mut bytes, chunk, length)?;
    }
    Ok(result.finish(bytes)?)
}
