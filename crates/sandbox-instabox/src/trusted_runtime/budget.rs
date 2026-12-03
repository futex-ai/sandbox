//! Absolute budget and phase-independent classifications for trusted exec calls.

use std::time::Duration;

use tokio::time::Instant;

use crate::InstaboxSandboxBackend;
use crate::error::{Error, Result};

/// A trusted runtime step either completed, expired, or failed.
pub(crate) type StepResult<T> = std::result::Result<T, StepError>;

/// Separates clock expiry, unavailable transport, and an explicit boundary refusal.
#[derive(Debug, thiserror::Error)]
pub(crate) enum StepError {
    /// The absolute budget expired.
    #[error("[sandbox-instabox/budget] absolute process budget expired")]
    Expired,
    /// The provider failed while time remained or proved no exec started.
    #[error("[sandbox-instabox/budget] runtime step failed")]
    Failed(#[source] Error),
    /// The boundary helper refused to start workload work.
    #[error("[sandbox-instabox/budget] runtime boundary refused with code {0}")]
    Refused(i32),
}

/// Absolute budget shared by all execs of one attempt.
#[derive(Clone, Copy)]
pub(crate) struct Budget(pub(crate) Instant);

impl Budget {
    /// Rejects dispatch at or past the deadline.
    pub(crate) fn remaining(self) -> StepResult<Duration> {
        let remaining = self.0.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            Err(StepError::Expired)
        } else {
            Ok(remaining)
        }
    }

    /// Resolves a result at the deadline while preserving proof of a pre-start refusal.
    pub(crate) fn classify<T>(self, result: Result<T>) -> StepResult<T> {
        if let Err(error @ Error::ExecRefused(_)) = result {
            return Err(StepError::Failed(error));
        }
        self.remaining()?;
        match result {
            Ok(value) => Ok(value),
            Err(error) => Err(StepError::Failed(error)),
        }
    }
}

/// Maps preparation failures for file and process calls.
#[track_caller]
pub(crate) fn preparation_error(
    backend: &InstaboxSandboxBackend,
    error: StepError,
) -> sandbox_interface::Error {
    let internal = match &error {
        StepError::Refused(_) | StepError::Failed(Error::InvalidRequest) => true,
        StepError::Failed(Error::ExecRefused(cause)) => matches!(**cause, Error::InvalidRequest),
        _ => false,
    };
    if internal {
        sandbox_interface::Error::internal_with(error, "InstaBox runtime preparation")
    } else {
        backend.runtime_unavailable()
    }
}
