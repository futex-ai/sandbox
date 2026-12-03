//! Definitive snapshot capture refusals.

use thiserror::Error;

use crate::{SandboxStartRetry, TemporaryStartRefusalReason};

/// A definitive refusal that proves the provider created no snapshot.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
#[error("[sandbox_interface/snapshot_capture_refusal] temporary capture refusal: {reason:?}")]
pub struct SnapshotCaptureRefusal {
    /// Typed provider reason for refusing the capture.
    pub reason: TemporaryStartRefusalReason,
    /// Exact provider-supplied retry timing.
    pub retry: SandboxStartRetry,
}
