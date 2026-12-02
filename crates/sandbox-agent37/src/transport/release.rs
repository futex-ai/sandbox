//! Delivery evidence for a resize release at the exec dispatch boundary.

use std::sync::atomic::{AtomicU8, Ordering};

const UNSENT: u8 = 0;
const POSSIBLY_SENT: u8 = 1;
const CLOSED: u8 = 2;

/// Tracks possible delivery and lets the caller fence an unsent release.
#[derive(Default)]
pub(crate) struct ReleaseDispatch(AtomicU8);

impl ReleaseDispatch {
    pub(super) fn begin(&self) -> bool {
        matches!(
            self.0
                .compare_exchange(UNSENT, POSSIBLY_SENT, Ordering::Relaxed, Ordering::Relaxed),
            Ok(_) | Err(POSSIBLY_SENT)
        )
    }

    pub(super) fn record_not_started(&self) {
        self.0.store(UNSENT, Ordering::Relaxed);
    }

    /// Reports whether the sandbox could have received the release.
    pub(crate) fn may_have_sent(&self) -> bool {
        self.0.load(Ordering::Relaxed) == POSSIBLY_SENT
    }

    /// Prevents dispatch if there is no release that could have arrived.
    pub(crate) fn close_if_unsent(&self) -> bool {
        self.0
            .compare_exchange(UNSENT, CLOSED, Ordering::Relaxed, Ordering::Relaxed)
            != Err(POSSIBLY_SENT)
    }
}
