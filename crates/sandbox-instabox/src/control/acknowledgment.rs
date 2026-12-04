//! Control status mapping for reads and mutations.

use crate::error::Error;

use super::payload::InstaboxProviderError;

pub(super) fn read_status(status: u16) -> Error {
    match status {
        401 | 403 => Error::Unauthorized,
        404 => Error::NotFound,
        400 | 402 | 409 => Error::InvalidRequest,
        _ => Error::Unavailable,
    }
}

pub(super) fn mutation_status(status: u16) -> Error {
    match status {
        400 | 401 | 402 | 403 | 404 | 409 => read_status(status),
        _ => Error::DeliveryAmbiguous,
    }
}

/// Identifies a definitive rejection of a mutation from its status and error envelope.
pub(crate) fn confirmed_mutation_rejection(status: u16, body: &[u8]) -> Option<Error> {
    let error = InstaboxProviderError::from_envelope(body)?;
    match (status, error.code.as_str()) {
        (400..=404, _) => Some(mutation_status(status)),
        (409, "machine_not_running") => Some(Error::MachineNotRunning),
        (429, "quota_exceeded") => Some(Error::AccountQuotaExceeded),
        _ => None,
    }
}

#[cfg(test)]
#[path = "_tests_/acknowledgment_tests.rs"]
mod acknowledgment_tests;
