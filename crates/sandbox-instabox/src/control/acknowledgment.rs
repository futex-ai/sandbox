//! Control status mapping for reads and mutations.

use crate::error::Error;

pub(super) fn read_status(status: u16) -> Error {
    match status {
        401 | 403 => Error::Unauthorized,
        404 => Error::NotFound,
        400 | 402 | 409 => Error::InvalidRequest,
        _ => Error::Unavailable,
    }
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Control mutations use this map.")
)]
pub(super) fn mutation_status(status: u16) -> Error {
    match status {
        400 | 401 | 402 | 403 | 404 | 409 => read_status(status),
        _ => Error::DeliveryAmbiguous,
    }
}

#[cfg(test)]
#[path = "_tests_/acknowledgment_tests.rs"]
mod acknowledgment_tests;
