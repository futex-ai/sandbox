//! Bounded JSON decoding without provider text in diagnostics.

use std::fmt;

use serde::{Deserialize, de::DeserializeOwned};

use crate::error::{Error, Result};

/// Machine-readable failure fields from InstaBox.
#[derive(Clone, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstaboxProviderError {
    /// Machine-readable error code.
    pub code: String,
    /// Whether the provider says the request may succeed later.
    pub retryable: bool,
    /// Provider qualifier for the error code.
    pub reason: Option<String>,
    /// Provider-supplied delay in seconds.
    pub retry_after_seconds: Option<u64>,
    /// Active operation on a conflict, when supplied.
    pub operation_id: Option<String>,
}

impl InstaboxProviderError {
    /// Reads only the machine-readable fields of a provider error envelope.
    #[must_use]
    pub fn from_envelope(body: &[u8]) -> Option<Self> {
        serde_json::from_slice::<ErrorEnvelope>(body)
            .ok()
            .map(|envelope| envelope.error)
    }
}

impl fmt::Debug for InstaboxProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InstaboxProviderError")
            .field("retryable", &self.retryable)
            .field("retry_after_seconds", &self.retry_after_seconds)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: InstaboxProviderError,
}

pub(super) fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    match serde_json::from_slice(body) {
        Ok(value) => Ok(value),
        Err(_) => Err(Error::InvalidResponse),
    }
}
