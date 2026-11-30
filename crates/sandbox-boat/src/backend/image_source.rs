//! Image input validation and eligibility checks for the caller-owned Boat source.

use sandbox_interface::{Error, ProviderRef, RealizeImageFileInput, Result, SandboxState};

use crate::files;

use super::{access_gate, configured::BoatSandboxBackend};

/// Applies the Boat file writer's lexical checks before accessing the source.
pub(super) fn validate_file(input: &RealizeImageFileInput) -> Result<()> {
    files::validation::validate(&input.root, &input.path, input.bytes.len())
}

/// Requires a ready, capture-enabled source that Boat confirms has no creator logins.
pub(super) async fn require_ready(
    backend: &BoatSandboxBackend,
    source_provider_ref: &ProviderRef,
) -> Result<()> {
    let source = access_gate::read(
        backend.control.as_ref(),
        &backend.config,
        source_provider_ref,
    )
    .await?;
    let state = access_gate::resumable_state(&source)?;
    if state != SandboxState::Ready {
        return Err(Error::SandboxStateConflict { state });
    }
    if source.holds_creator_logins != Some(false) {
        return Err(Error::SandboxStateConflict {
            state: SandboxState::Failed,
        });
    }
    Ok(())
}
