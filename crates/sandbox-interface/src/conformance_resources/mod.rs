//! Resource tracking and lifecycle checks shared by the conformance probes.

use std::time::Duration;

mod ledger;
mod readiness;
mod snapshots;

pub(crate) use ledger::{ConformanceResources, TokioRecoverySleeper, finish};

const RECOVERY_INTERVAL: Duration = Duration::from_secs(1);
const RECOVERY_WAITS: usize = 60;

#[cfg(test)]
pub(crate) use ledger::RecoverySleeperMock;
#[cfg(test)]
#[path = "../_tests_/conformance_readiness_tests.rs"]
mod conformance_readiness_tests;
#[cfg(test)]
#[path = "../_tests_/conformance_start_refusal_tests.rs"]
mod conformance_start_refusal_tests;
