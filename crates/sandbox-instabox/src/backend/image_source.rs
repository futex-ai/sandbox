//! Lexical input checks and capture eligibility for the image source.

use sandbox_interface::{Error, ProviderRef, RealizeImageFileInput, Result, SandboxState};

use crate::files::validation;

use super::{configured::InstaboxSandboxBackend, identity};

/// Checks an image input with the same validation as the public file writer.
pub(super) fn validate_file(input: &RealizeImageFileInput) -> Result<()> {
    validation::validate(&input.root, &input.path, input.bytes.len())
}

/// Checks the source class and the persistent lifetime that permits snapshot capture.
pub(super) async fn require_capture_lifetime(
    backend: &InstaboxSandboxBackend,
    source: &ProviderRef,
) -> Result<()> {
    let machine = backend.read_machine(source.as_str()).await?;
    identity::require_snapshot_consumer(&machine.metadata)?;
    if !identity::lifetime(&machine.metadata).is_idle_auto_pause() {
        return Err(Error::SandboxStateConflict {
            state: SandboxState::Failed,
        });
    }
    Ok(())
}
