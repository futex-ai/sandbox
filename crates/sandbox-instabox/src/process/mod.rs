//! Trusted collected, incremental, and stateless process execution.

mod cleanup;
pub(crate) mod collected;
pub(crate) mod execution;
mod framing;
mod launch;
mod reader;
pub(crate) mod settings;
mod sse;
pub(crate) mod stream;
mod wait;

#[cfg(test)]
#[path = "_tests_/drop_tests.rs"]
mod drop_tests;

#[cfg(test)]
#[path = "_tests_/timing_support.rs"]
mod timing_support;

#[cfg(test)]
#[path = "_tests_/timing_tests.rs"]
mod timing_tests;
