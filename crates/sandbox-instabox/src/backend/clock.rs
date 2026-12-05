//! Time boundary for one-shot deletion deadlines.

use std::time::SystemTime;

/// Clock used to compare the current time with a one-shot deletion deadline.
#[cfg_attr(test, unimock::unimock(api = InstaboxClockMock))]
pub trait InstaboxClock: Send + Sync {
    /// Returns the current wall-clock time.
    fn now(&self) -> SystemTime;
}

/// The system wall clock.
pub(super) struct SystemClock;

impl InstaboxClock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}
