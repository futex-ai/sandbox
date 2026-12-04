//! Confined reads and atomic writes through the trusted file helpers.

mod attempt;
pub(crate) mod read;
pub(crate) mod validation;
pub(crate) mod write;

#[cfg(test)]
#[path = "_tests_/transfer_bound_tests.rs"]
mod transfer_bound_tests;
