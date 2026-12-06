//! Definitive failures recognized by status and machine-readable code.

use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::{StatusCode, header::HeaderValue};
use sandbox_interface::{
    BillingRefusalReason, SandboxStartRefusal, SandboxStartRetry, SnapshotCaptureRefusal,
    TemporaryStartRefusalReason,
};
use serde::{Deserialize, de::IgnoredAny};

use crate::{
    error::Error,
    reply,
    transport::{Plane, Response},
};

/// Machine-readable codes used by the control and exec clients.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Code {
    /// The API key failed validation.
    InvalidApiKey,
    /// The deployment refused the caller's IP address.
    IpNotAllowed,
    /// The provider could not accept the request.
    InvalidRequest,
    /// The instance is suspended.
    InstanceSuspended,
    /// The account has insufficient balance to start an instance or save a snapshot.
    InsufficientBalance,
    /// The account reached its instance limit.
    InstanceLimitReached,
    /// Capacity is unavailable for create.
    NoCapacity,
    /// Capacity is unavailable for start.
    CapacityUnavailable,
    /// The provider asks the caller to retry.
    TryAgain,
    /// The instance could not save its memory during sleep.
    MemoryNotSaved,
    /// The instance failed to wake during exec.
    WakeFailed,
    /// The instance wake timed out during exec.
    WakeTimeout,
    /// The provider sent an unrecognized code.
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize)]
struct Envelope {
    error: Payload,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Payload {
    Object {
        code: Code,
        #[serde(rename = "message")]
        _message: IgnoredAny,
    },
    Flat(Code),
}

/// Reads the error code from the envelope accepted on the selected plane.
pub(crate) fn code(plane: Plane, body: &[u8]) -> Option<Code> {
    let envelope: Envelope = reply::decode(body)?;
    match (plane, envelope.error) {
        (_, Payload::Object { code, .. }) | (Plane::Exec, Payload::Flat(code)) => Some(code),
        (Plane::Control, Payload::Flat(_)) => None,
    }
}

pub(super) fn create_failure(response: &Response) -> Error {
    start_failure(
        response,
        control_code(response),
        (StatusCode::SERVICE_UNAVAILABLE, Code::NoCapacity),
    )
}

/// Reads the control-plane code without retaining provider text.
pub(super) fn control_code(response: &Response) -> Option<Code> {
    code(Plane::Control, &response.body)
}

/// Converts the documented start refusals for the selected route.
pub(super) fn start_failure(
    response: &Response,
    code: Option<Code>,
    capacity: (StatusCode, Code),
) -> Error {
    let reason = match (response.status, code) {
        (StatusCode::PAYMENT_REQUIRED, Some(Code::InsufficientBalance)) => {
            return Error::StartRefused {
                refusal: SandboxStartRefusal::Billing {
                    reason: BillingRefusalReason::BillingRequired,
                },
            };
        }
        (StatusCode::CONFLICT, Some(Code::InstanceLimitReached)) => {
            TemporaryStartRefusalReason::AccountConcurrencyLimit
        }
        (status, Some(code)) if (status, code) == capacity => {
            TemporaryStartRefusalReason::OutOfCapacity
        }
        _ => return Error::Unavailable,
    };
    Error::StartRefused {
        refusal: SandboxStartRefusal::Temporary {
            reason,
            retry: retry_timing(response.retry_after.as_ref()),
        },
    }
}

/// Converts the one capture answer that proves no template was created.
pub(super) fn capture_failure(response: &Response) -> Error {
    match (response.status, control_code(response)) {
        (StatusCode::PAYMENT_REQUIRED, Some(Code::InsufficientBalance)) => Error::CaptureRefused {
            refusal: SnapshotCaptureRefusal::Billing {
                reason: BillingRefusalReason::BillingRequired,
            },
        },
        _ => Error::Unavailable,
    }
}

pub(super) fn read_failure(plane: Plane, response: &Response) -> Error {
    match (response.status, code(plane, &response.body)) {
        (StatusCode::NOT_FOUND, _) => Error::NotFound,
        (StatusCode::UNAUTHORIZED, Some(Code::InvalidApiKey))
        | (StatusCode::FORBIDDEN, Some(Code::IpNotAllowed)) => Error::Unauthorized,
        _ => Error::Unavailable,
    }
}

fn retry_timing(header: Option<&HeaderValue>) -> SandboxStartRetry {
    let value = header.and_then(|header| header.to_str().ok());
    SandboxStartRetry {
        retry_after: value
            .and_then(|value| value.parse().ok())
            .map(Duration::from_secs),
        next_start_at: value
            .and_then(|value| DateTime::parse_from_rfc2822(value).ok())
            .map(|value| value.with_timezone(&Utc)),
    }
}

#[cfg(test)]
#[path = "../_tests_/refusal_tests.rs"]
mod refusal_tests;
