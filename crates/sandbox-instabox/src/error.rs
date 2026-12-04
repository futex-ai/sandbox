//! Typed failures at the InstaBox provider boundary.

use internal_error::InternalError;
use sandbox_interface::SandboxStartRefusal;
use thiserror::Error;

/// InstaBox configuration, transport, and control failures.
#[derive(Debug, Error, internal_error::ErrorContract)]
pub enum Error {
    /// The configuration or request failed validation before dispatch.
    #[error("[sandbox_instabox/error] invalid configuration or request")]
    InvalidRequest,
    /// The deployment identity is empty, padded, or too long.
    #[error("[sandbox_instabox/error] invalid deployment identity")]
    InvalidDeploymentId,
    /// The snapshot identity cannot be used as a create source.
    #[error("[sandbox_instabox/error] invalid snapshot identity")]
    InvalidSnapshotId,
    /// The provider could not find the requested resource.
    #[error("[sandbox_instabox/error] provider resource was not found")]
    NotFound,
    /// The provider refused authorization.
    #[error("[sandbox_instabox/error] provider authorization failed")]
    Unauthorized,
    /// The provider refused the request because an account quota is exhausted.
    #[error("[sandbox_instabox/error] provider account quota exceeded")]
    AccountQuotaExceeded,
    /// A provider read or deletion is unavailable.
    #[error("[sandbox_instabox/error] provider is unavailable")]
    Unavailable,
    /// The provider refused the exec before a command could start.
    #[error("[sandbox_instabox/error] exec refused before start")]
    ExecRefused(#[source] Box<Error>),
    /// The provider refused a mutation because the machine was not running.
    #[error("[sandbox_instabox/error] machine was not running")]
    MachineNotRunning,
    /// A mutation has an uncertain outcome.
    #[error("[sandbox_instabox/error] mutation delivery is ambiguous")]
    DeliveryAmbiguous,
    /// A successful response did not have the required shape.
    #[error("[sandbox_instabox/error] invalid provider response")]
    InvalidResponse,
    /// Provider inventory repeated a cursor or machine or exceeded the page bound.
    #[error("[sandbox_instabox/error] invalid provider pagination")]
    InvalidPagination,
    /// A provider response exceeded the byte limit.
    #[error("[sandbox_instabox/error] provider response exceeded its byte limit")]
    ResponseTooLarge,
    /// The provider definitively refused the start.
    #[error("[sandbox_instabox/error] start refused: {refusal}")]
    StartRefused {
        /// Provider-neutral refusal and any supplied retry timing.
        refusal: SandboxStartRefusal,
    },
    /// A resume could not restore memory and left the machine stopped.
    #[error("[sandbox_instabox/error] machine restore failed")]
    RestoreFailed,
    /// An unexpected implementation failure with its typed source.
    #[error("[sandbox_instabox/error] internal failure")]
    Internal(#[from] InternalError),
}

/// Result at the InstaBox provider boundary.
pub(crate) type Result<T> = std::result::Result<T, Error>;
