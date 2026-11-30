//! Process-local deadline reservations for Boat sandbox access.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use sandbox_interface::{ProviderRef, Result};
use tokio::sync;

use crate::{
    config::BoatAdapterConfig,
    control::types::BoatSandbox,
    runtime_conventions::{MAX_TTL_SECONDS, valid_ttl_seconds},
};

use super::mapping;

const PRUNE_INTERVAL: Duration = Duration::from_secs(60);

type SandboxReservation = Arc<sync::Mutex<DeadlineReservation>>;

#[derive(Default)]
struct Reservations {
    sandboxes: HashMap<(String, String), SandboxReservation>,
    prune_after: Option<Instant>,
}

impl Reservations {
    fn prune_if_due(&mut self, now: Instant) {
        if self.prune_after.is_some_and(|after| now < after) {
            return;
        }
        self.sandboxes
            .retain(|_, reservation| match Arc::get_mut(reservation) {
                Some(idle) => idle.get_mut().until.is_some_and(|until| until > now),
                None => true,
            });
        self.prune_after = now.checked_add(PRUNE_INTERVAL);
    }
}

/// Shares one lock across runtimes and backends that use the same API and sandbox.
pub(super) fn for_sandbox(
    config: &BoatAdapterConfig,
    provider_ref: &ProviderRef,
) -> SandboxReservation {
    static RESERVATIONS: LazyLock<Mutex<Reservations>> = LazyLock::new(Mutex::default);
    let mut reservations = RESERVATIONS.lock().unwrap_or_else(PoisonError::into_inner);
    reservations.prune_if_due(Instant::now());
    Arc::clone(
        reservations
            .sandboxes
            .entry((
                config.api_base().to_owned(),
                provider_ref.as_str().to_owned(),
            ))
            .or_default(),
    )
}

/// The latest absolute stop deadline reserved in this process.
#[derive(Default)]
pub(super) struct DeadlineReservation {
    until: Option<Instant>,
}

impl DeadlineReservation {
    /// Records the new deadline before dispatch in case its acknowledgment is lost.
    pub(super) fn reserve(
        &mut self,
        sandbox: &BoatSandbox,
        requested: Duration,
        backend_id: &str,
    ) -> Result<u32> {
        let observed = remaining_archive_time(sandbox).unwrap_or_default();
        let now = Instant::now();
        let known = self.until.map(|until| until.saturating_duration_since(now));
        let remaining = requested.max(known.unwrap_or_default()).max(observed);
        let seconds = remaining
            .as_secs()
            .saturating_add(u64::from(remaining.subsec_nanos() != 0));
        let ttl_seconds = u32::try_from(seconds)
            .ok()
            .filter(|seconds| valid_ttl_seconds(*seconds))
            .ok_or_else(|| mapping::backend_unavailable(backend_id))?;
        let until = now
            .checked_add(Duration::from_secs(seconds))
            .ok_or_else(|| mapping::backend_unavailable(backend_id))?;
        self.until = Some(until);
        Ok(ttl_seconds)
    }

    /// Drops reservations that a stop ended, so a resume starts from the idle timeout.
    pub(super) fn forget(&mut self) {
        self.until = None;
    }

    /// Retains a later deadline from Boat's acknowledgment for future gate reads.
    pub(super) fn confirm(&mut self, sandbox: &BoatSandbox) {
        let observed =
            remaining_archive_time(sandbox).and_then(|left| Instant::now().checked_add(left));
        self.until = self.until.max(observed);
    }
}

fn remaining_archive_time(sandbox: &BoatSandbox) -> Option<Duration> {
    let archive_after = DateTime::parse_from_rfc3339(sandbox.archive_after.as_deref()?).ok()?;
    archive_after
        .signed_duration_since(Utc::now())
        .to_std()
        .ok()
        .map(|remaining| remaining.min(Duration::from_secs(MAX_TTL_SECONDS.into())))
}
