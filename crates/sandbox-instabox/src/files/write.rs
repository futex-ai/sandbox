//! Verified payload assembly and atomic commit-or-revoke replacement.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{BackendWriteFileRequest, Error, FILE_TRANSFER_MAX_BYTES, Result};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes,
    manifest::Manifest,
    staged::{CHUNK_BYTES, StagedPayload},
};
use tokio::time::Instant;

use crate::{
    InstaboxSandboxBackend,
    runtime::exec::ExecResult,
    transport::runtime::MAX_STDIN_BYTES,
    trusted_runtime::{attempt::Attempt, budget::StepResult},
};

use super::{
    attempt::{FILE_BUDGET, prepare},
    validation,
};

const MAX_INLINE_BYTES: usize = MAX_STDIN_BYTES / 4 * 3;

/// Replaces a regular file and reconciles any uncertain writer result.
pub(crate) async fn write(
    backend: &InstaboxSandboxBackend,
    request: BackendWriteFileRequest,
) -> Result<()> {
    validation::validate(&request.root, &request.path, request.bytes.len())?;
    let deadline = Instant::now() + FILE_BUDGET;
    let manifest = || Manifest::Write {
        root: request.root,
        path: request.path,
        payload: StagedPayload::new(&request.bytes),
        retain_fence: true,
    };
    let attempt = prepare(backend, &request.sandbox_provider_ref, manifest, deadline).await?;
    if !assemble(&attempt, &request.bytes)
        .await
        .as_ref()
        .is_ok_and(ExecResult::succeeded)
    {
        let _ = attempt.cleanup("reconcile-resolved").await;
        let _ = attempt.cleanup("clean").await;
        return Err(backend.runtime_unavailable());
    }
    let written = attempt.run("write").await;
    if written.as_ref().is_ok_and(ExecResult::succeeded) {
        let _ = attempt.cleanup("clean").await;
        return Ok(());
    }
    reconcile(backend, &attempt, precommit(written)).await
}

async fn assemble(attempt: &Attempt, bytes: &[u8]) -> StepResult<ExecResult> {
    if bytes.len() <= MAX_INLINE_BYTES {
        return attempt.assemble_inline(STANDARD.encode(bytes)).await;
    }
    for (index, chunk) in bytes.chunks(CHUNK_BYTES).enumerate() {
        attempt.upload_chunk(index, chunk.to_vec()).await?;
    }
    attempt.run("assemble").await
}

fn precommit(result: StepResult<ExecResult>) -> Option<i32> {
    result
        .ok()
        .filter(ExecResult::quiet_exit)
        .map(|output| output.exit_code)
        .filter(|code| {
            matches!(
                *code,
                exit_codes::INVALID_ROOT
                    ..=exit_codes::INVALID_PATH
                        | exit_codes::WRITE_REVOKED
                        | exit_codes::STAGED_PAYLOAD_INVALID
            )
        })
}

async fn reconcile(
    backend: &InstaboxSandboxBackend,
    attempt: &Attempt,
    precommit: Option<i32>,
) -> Result<()> {
    let action = if precommit.is_some() {
        "reconcile-resolved"
    } else {
        "reconcile"
    };
    if let Ok(output) = attempt.cleanup(action).await {
        if output.quiet_exit() && output.exit_code == exit_codes::WRITE_COMMITTED {
            let _ = attempt.cleanup("clean").await;
            return Ok(());
        }
        if output.succeeded() {
            let _ = attempt.cleanup("clean").await;
            return Err(rejected(backend, precommit));
        }
    }
    if precommit.is_some() {
        return Err(rejected(backend, precommit));
    }
    Err(Error::FileWriteUnconfirmed)
}

fn rejected(backend: &InstaboxSandboxBackend, code: Option<i32>) -> Error {
    match code {
        Some(exit_codes::INVALID_ROOT) => Error::InvalidFilePath { field: "root" },
        Some(exit_codes::INVALID_PATH) => Error::InvalidFilePath { field: "path" },
        Some(exit_codes::NOT_REGULAR) => Error::FileNotRegular,
        Some(exit_codes::TOO_LARGE) => Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        },
        _ => backend.runtime_unavailable(),
    }
}
