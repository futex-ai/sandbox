//! Trusted collected, incremental, and stateless process execution.

mod cleanup;
pub(crate) mod collected;
pub(crate) mod execution;
mod framing;
mod launch;
mod reader;
mod settings;
mod sse;
mod stream;
mod wait;

#[cfg(test)]
#[path = "_tests_/drop_tests.rs"]
mod drop_tests;
