//! Explicit control response and timeout budgets.

use std::time::Duration;

use crate::error::{Error, Result};

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_SNAPSHOT_LIST_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Bounded HTTP settings for InstaBox control requests.
#[derive(Clone, Copy, Debug)]
pub struct InstaboxHttpSettings {
    /// Maximum connection setup duration.
    pub connect_timeout: Duration,
    /// Maximum time without a response or its next chunk.
    pub read_timeout: Duration,
    /// Absolute budget for one request, including its response body.
    pub request_timeout: Duration,
    /// General response limit in bytes, including error responses.
    pub max_response_bytes: usize,
    /// Response limit in bytes for `GET /v1/snapshots`, including error responses.
    ///
    /// Defaults to 8 MiB. Accepts 1 byte through 8 MiB.
    pub max_snapshot_list_response_bytes: usize,
}

impl Default for InstaboxHttpSettings {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            read_timeout: Duration::from_secs(35),
            request_timeout: MAX_REQUEST_TIMEOUT,
            max_response_bytes: MAX_RESPONSE_BYTES,
            max_snapshot_list_response_bytes: MAX_SNAPSHOT_LIST_RESPONSE_BYTES,
        }
    }
}

impl InstaboxHttpSettings {
    pub(super) fn validate(self) -> Result<()> {
        if self.connect_timeout.is_zero()
            || self.read_timeout.is_zero()
            || self.request_timeout.is_zero()
            || self.request_timeout > MAX_REQUEST_TIMEOUT
            || self.connect_timeout > self.request_timeout
            || self.read_timeout > self.request_timeout
            || !(1..=MAX_RESPONSE_BYTES).contains(&self.max_response_bytes)
            || !(1..=MAX_SNAPSHOT_LIST_RESPONSE_BYTES)
                .contains(&self.max_snapshot_list_response_bytes)
        {
            return Err(Error::InvalidRequest);
        }
        Ok(())
    }
}
