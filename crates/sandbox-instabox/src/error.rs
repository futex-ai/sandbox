//! Typed failures at the InstaBox provider boundary.

use internal_error::InternalError;
use thiserror::Error;

/// InstaBox configuration, transport, and control failures.
#[derive(Debug, Error, internal_error::ErrorContract)]
pub enum Error {
    /// The configuration or request failed validation before dispatch.
    #[error("[sandbox_instabox/error] invalid configuration or request")]
    InvalidRequest,
    /// The provider could not find the requested resource.
    #[error("[sandbox_instabox/error] provider resource was not found")]
    NotFound,
    /// The provider refused authorization.
    #[error("[sandbox_instabox/error] provider authorization failed")]
    Unauthorized,
    /// A provider read or deletion is unavailable.
    #[error("[sandbox_instabox/error] provider is unavailable")]
    Unavailable,
    /// A mutation has an uncertain outcome.
    #[error("[sandbox_instabox/error] mutation delivery is ambiguous")]
    DeliveryAmbiguous,
    /// A successful response did not have the required shape.
    #[error("[sandbox_instabox/error] invalid provider response")]
    InvalidResponse,
    /// A provider response exceeded the byte limit.
    #[error("[sandbox_instabox/error] provider response exceeded its byte limit")]
    ResponseTooLarge,
    /// An unexpected implementation failure with its typed source.
    #[error("[sandbox_instabox/error] internal failure")]
    Internal(#[from] InternalError),
}

/// Result at the InstaBox provider boundary.
pub(crate) type Result<T> = std::result::Result<T, Error>;
