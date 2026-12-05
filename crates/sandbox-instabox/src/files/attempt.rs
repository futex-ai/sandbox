//! Access and bootstrap under a single regular-file operation budget.

use std::time::Duration;

use sandbox_interface::{ProviderRef, Result};
use sandbox_runtime_assets::trusted_runtime::manifest::Manifest;
use tokio::time::Instant;

use crate::{
    InstaboxSandboxBackend,
    backend::access_gate::AccessPolicy,
    trusted_runtime::{
        attempt::{Attempt, CLEANUP_TIMEOUT},
        budget::preparation_error,
    },
};

/// The bound for a read and for a write that its writer confirms.
const FILE_BUDGET: Duration = Duration::from_secs(300);
/// The transfer and writer work ends early enough that the trailing `clean` fits.
const WORK_BUDGET: Duration = FILE_BUDGET.saturating_sub(CLEANUP_TIMEOUT);

/// Returns the deadline for access, preparation, transfer, and writer work.
pub(super) fn work_deadline() -> Instant {
    Instant::now() + WORK_BUDGET
}

pub(super) async fn prepare(
    backend: &InstaboxSandboxBackend,
    provider_ref: &ProviderRef,
    manifest: impl FnOnce() -> Manifest,
    deadline: Instant,
) -> Result<Attempt> {
    let Some(access) = backend
        .open_runtime(provider_ref, deadline, AccessPolicy::WakeOnUse)
        .await?
    else {
        return Err(backend.runtime_unavailable());
    };
    let Some(transport) = backend.runtime.clone() else {
        return Err(backend.runtime_unavailable());
    };
    match Attempt::prepare(
        transport,
        access.machine,
        access.controller,
        manifest(),
        deadline,
    )
    .await
    {
        Ok(attempt) => Ok(attempt),
        Err(error) => Err(preparation_error(backend, error)),
    }
}
