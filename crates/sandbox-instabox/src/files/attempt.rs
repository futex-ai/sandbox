//! Access and bootstrap under a single regular-file operation budget.

use std::time::Duration;

use sandbox_interface::{ProviderRef, Result};
use sandbox_runtime_assets::trusted_runtime::manifest::Manifest;
use tokio::time::Instant;

use crate::{
    InstaboxSandboxBackend,
    backend::access_gate::AccessPolicy,
    trusted_runtime::{attempt::Attempt, budget::preparation_error},
};

pub(super) const FILE_BUDGET: Duration = Duration::from_secs(300);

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
