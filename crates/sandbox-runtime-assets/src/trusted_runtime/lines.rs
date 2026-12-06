//! Incremental bounded line storage for runtime stream framing.

use thiserror::Error;

/// A line exceeded its framing limit.
#[derive(Debug, Error)]
pub enum LineError {
    /// A line, including its delimiter, is longer than the supplied bound.
    #[error("[sandbox-runtime-assets/lines] runtime line exceeds its byte limit")]
    TooLong,
}

/// Retains a partial line across reads.
#[derive(Default)]
pub struct Lines {
    pending: Vec<u8>,
}

impl Lines {
    /// Consumes bytes through the next newline and returns that line without its delimiter.
    pub fn take(
        &mut self,
        bytes: &mut &[u8],
        maximum: usize,
    ) -> Result<Option<Vec<u8>>, LineError> {
        let end = bytes.iter().position(|b| *b == b'\n');
        let count = end.map_or(bytes.len(), |n| n + 1);
        if count > maximum.saturating_sub(self.pending.len()) {
            return Err(LineError::TooLong);
        }
        self.pending.extend_from_slice(&bytes[..count]);
        *bytes = &bytes[count..];
        if end.is_none() {
            return Ok(None);
        }
        self.pending.pop();
        Ok(Some(std::mem::take(&mut self.pending)))
    }
    /// Returns whether there is no partial line waiting for a delimiter.
    pub fn empty(&self) -> bool {
        self.pending.is_empty()
    }
}
