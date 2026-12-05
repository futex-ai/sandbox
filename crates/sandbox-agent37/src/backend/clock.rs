//! Time boundary for one-shot deadlines.

use std::time::{SystemTime, UNIX_EPOCH};

/// Clock used for one-shot lifecycle decisions.
#[cfg_attr(test, unimock::unimock(api = Agent37ClockMock))]
pub trait Agent37Clock: Send + Sync {
    /// Returns the current time in whole seconds from the Unix epoch.
    fn unix_seconds(&self) -> u64;
}

pub(super) struct SystemClock;

impl Agent37Clock for SystemClock {
    fn unix_seconds(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    }
}
