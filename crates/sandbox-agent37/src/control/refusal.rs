//! Definitive failures recognized by status and machine-readable code.

use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::{StatusCode, header::HeaderValue};
use sandbox_interface::{
    BillingRefusalReason, SandboxStartRefusal, SandboxStartRetry, TemporaryStartRefusalReason,
};
use serde::{Deserialize, de::IgnoredAny};

use crate::{
    error::Error,
    transport::{Plane, Response},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Code {
    InvalidApiKey,
    IpNotAllowed,
    InvalidRequest,
    InstanceSuspended,
    InsufficientBalance,
    InstanceLimitReached,
    NoCapacity,
    TryAgain,
    WakeFailed,
    WakeTimeout,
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

pub(crate) fn code(plane: Plane, body: &[u8]) -> Option<Code> {
    let envelope: Envelope = serde_json::from_slice(body).ok()?;
    match (plane, envelope.error) {
        (_, Payload::Object { code, .. }) | (Plane::Exec, Payload::Flat(code)) => Some(code),
        (Plane::Control, Payload::Flat(_)) => None,
    }
}

pub(super) fn create_failure(response: &Response) -> Error {
    let reason = match (response.status, code(Plane::Control, &response.body)) {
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
        (StatusCode::SERVICE_UNAVAILABLE, Some(Code::NoCapacity)) => {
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
