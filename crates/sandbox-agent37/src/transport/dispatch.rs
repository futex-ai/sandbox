//! Delivery evidence for a named exec across its dispatch attempts.

use std::sync::atomic::{AtomicU8, Ordering};

const UNSENT: u8 = 0;
const POSSIBLY_SENT: u8 = 1;
const CLOSED: u8 = 2;

/// Tracks possible delivery and lets the caller fence an unsent exec.
#[derive(Default)]
pub(crate) struct ExecDispatch(AtomicU8);

impl ExecDispatch {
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

    /// Reports whether any send could have reached the sandbox.
    pub(crate) fn may_have_sent(&self) -> bool {
        self.0.load(Ordering::Relaxed) == POSSIBLY_SENT
    }

    /// Prevents dispatch if no send could have reached the sandbox.
    pub(crate) fn close_if_unsent(&self) -> bool {
        self.0
            .compare_exchange(UNSENT, CLOSED, Ordering::Relaxed, Ordering::Relaxed)
            != Err(POSSIBLY_SENT)
    }
}
