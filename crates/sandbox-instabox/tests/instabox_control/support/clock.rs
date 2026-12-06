//! Fixed wall clocks for one-shot deletion deadlines.

use std::{sync::Arc, time::SystemTime};

use chrono::DateTime;
use sandbox_instabox::InstaboxClock;

/// A time after the fixture creation time and before every fixture deadline.
const FIXTURE_NOW: &str = "2026-12-01T12:00:30Z";

struct FixedClock(SystemTime);

impl InstaboxClock for FixedClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

/// Returns a clock that always reports the supplied RFC 3339 time.
pub(crate) fn fixed_at(time: &str) -> Arc<dyn InstaboxClock> {
    Arc::new(FixedClock(
        DateTime::parse_from_rfc3339(time).unwrap().into(),
    ))
}

/// Returns the clock that the fixture backends use.
pub(crate) fn fixture_clock() -> Arc<dyn InstaboxClock> {
    fixed_at(FIXTURE_NOW)
}
