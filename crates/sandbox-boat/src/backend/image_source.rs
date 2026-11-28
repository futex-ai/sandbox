//! Image input validation and eligibility checks for the caller-owned Boat source.

use sandbox_interface::{
    Error, FILE_TRANSFER_MAX_BYTES, FILE_TRANSFER_PATH_MAX_BYTES, ProviderRef,
    RealizeImageFileInput, Result, SandboxState,
};

use super::{configured::BoatSandboxBackend, resumable};

/// Applies the same lexical checks as the Boat file writer before accessing the source.
pub(super) fn validate_file(input: &RealizeImageFileInput) -> Result<()> {
    let root = input.root.as_str();
    let path = input.path.as_str();
    for (field, value) in [("root", root), ("path", path)] {
        if value.len() > FILE_TRANSFER_PATH_MAX_BYTES {
            return Err(Error::TextTooLarge {
                field,
                limit: FILE_TRANSFER_PATH_MAX_BYTES,
            });
        }
    }
    let valid = |value: &str| {
        !value.is_empty()
            && !value.contains('\0')
            && value
                .split('/')
                .all(|part| !matches!(part, "" | "." | ".."))
    };
    if root != "/" && !root.strip_prefix('/').is_some_and(valid) {
        return Err(Error::InvalidFilePath { field: "root" });
    }
    if !valid(path) {
        return Err(Error::InvalidFilePath { field: "path" });
    }
    if input.bytes.len() > FILE_TRANSFER_MAX_BYTES {
        return Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        });
    }
    Ok(())
}

/// Requires a ready, capture-enabled source that Boat confirms has no creator logins.
pub(super) async fn require_ready(
    backend: &BoatSandboxBackend,
    source_provider_ref: &ProviderRef,
) -> Result<()> {
    let source = resumable::read(backend, source_provider_ref).await?;
    let state = resumable::resumable_state(&source)?;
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
