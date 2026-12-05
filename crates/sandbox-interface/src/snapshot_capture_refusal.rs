//! Definitive snapshot capture refusals.

use thiserror::Error;

use crate::{BillingRefusalReason, SandboxStartRetry, TemporaryStartRefusalReason};

/// A definitive refusal that proves the provider created no snapshot.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum SnapshotCaptureRefusal {
    /// A temporary provider restriction blocks the capture.
    #[error("[sandbox_interface/snapshot_capture_refusal] temporary capture refusal: {reason:?}")]
    Temporary {
        /// Typed provider reason for a temporary refusal.
        reason: TemporaryStartRefusalReason,
        /// Exact provider-supplied retry timing.
        retry: SandboxStartRetry,
    },
    /// Billing or account compute allowance blocks the capture.
    #[error("[sandbox_interface/snapshot_capture_refusal] billing capture refusal: {reason:?}")]
    Billing {
        /// Typed billing or allowance restriction.
        reason: BillingRefusalReason,
    },
}
