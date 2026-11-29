//! Resource tracking and lifecycle checks shared by the conformance probes.

mod ledger;
mod readiness;

pub(crate) use ledger::{ConformanceResources, TokioRecoverySleeper, finish};

#[cfg(test)]
pub(crate) use ledger::RecoverySleeperMock;
#[cfg(test)]
#[path = "../_tests_/conformance_readiness_tests.rs"]
mod conformance_readiness_tests;
#[cfg(test)]
#[path = "../_tests_/conformance_start_refusal_tests.rs"]
mod conformance_start_refusal_tests;
