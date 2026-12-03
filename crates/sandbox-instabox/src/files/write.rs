//! Verified payload assembly and atomic commit-or-revoke replacement.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{
    BackendWriteFileRequest, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, Result,
};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes,
    manifest::Manifest,
    staged::{CHUNK_BYTES, StagedPayload},
};
use tokio::{sync::oneshot, time::Instant};

use crate::{
    InstaboxSandboxBackend, error,
    runtime::exec::ExecResult,
    transport::runtime::MAX_STDIN_BYTES,
    trusted_runtime::{
        attempt::Attempt,
        budget::{StepError, StepResult},
    },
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
    let unavailable = backend.runtime_unavailable();
    let (finished, result) = oneshot::channel();
    let _worker = tokio::spawn(async move {
        let result = replace(&attempt, &request.bytes, &finished, unavailable).await;
        let _ = finished.send(result);
    });
    match result.await {
        Ok(result) => result,
        Err(_) => Err(Error::FileWriteUnconfirmed),
    }
}

async fn replace(
    attempt: &Attempt,
    bytes: &[u8],
    finished: &oneshot::Sender<Result<()>>,
    unavailable: Error,
) -> Result<()> {
    if !assemble(attempt, bytes, finished).await {
        resolved_cleanup(attempt).await;
        return Err(unavailable);
    }
    let Ok(writer) = attempt.prepare_action("write") else {
        resolved_cleanup(attempt).await;
        return Err(unavailable);
    };
    if finished.is_closed() {
        resolved_cleanup(attempt).await;
        return Err(unavailable);
    }
    let written = match attempt.run_prepared(writer).await {
        Err(StepError::Failed(error::Error::ExecRefused(cause))) => {
            resolved_cleanup(attempt).await;
            return Err(match *cause {
                error::Error::NotFound => Error::NotFound {
                    resource: ResourceKind::Sandbox,
                },
                error::Error::InvalidRequest => {
                    Error::internal_with(*cause, "InstaBox writer exec")
                }
                _ => unavailable,
            });
        }
        result => result,
    };
    if written.as_ref().is_ok_and(ExecResult::succeeded) {
        let _ = attempt.cleanup("clean").await;
        return Ok(());
    }
    if let Some(code) = precommit(written) {
        return if resolved_cleanup(attempt).await {
            Ok(())
        } else {
            Err(rejected(code, unavailable))
        };
    }
    reconcile(attempt, unavailable).await
}

async fn assemble(attempt: &Attempt, bytes: &[u8], finished: &oneshot::Sender<Result<()>>) -> bool {
    if finished.is_closed() {
        return false;
    }
    if bytes.len() <= MAX_INLINE_BYTES {
        return attempt
            .assemble_inline(STANDARD.encode(bytes))
            .await
            .as_ref()
            .is_ok_and(ExecResult::succeeded);
    }
    for (index, chunk) in bytes.chunks(CHUNK_BYTES).enumerate() {
        if finished.is_closed() || attempt.upload_chunk(index, chunk.to_vec()).await.is_err() {
            return false;
        }
    }
    !finished.is_closed()
        && attempt
            .run("assemble")
            .await
            .as_ref()
            .is_ok_and(ExecResult::succeeded)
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

async fn resolved_cleanup(attempt: &Attempt) -> bool {
    let reconciled = attempt.cleanup("reconcile-resolved").await;
    let _ = attempt.cleanup("clean").await;
    reconciled.as_ref().is_ok_and(committed)
}

fn committed(output: &ExecResult) -> bool {
    output.quiet_exit() && output.exit_code == exit_codes::WRITE_COMMITTED
}

async fn reconcile(attempt: &Attempt, unavailable: Error) -> Result<()> {
    if let Ok(output) = attempt.cleanup("reconcile").await {
        if committed(&output) {
            let _ = attempt.cleanup("clean").await;
            return Ok(());
        }
        if output.succeeded() {
            let _ = attempt.cleanup("clean").await;
            return Err(unavailable);
        }
    }
    Err(Error::FileWriteUnconfirmed)
}

fn rejected(code: i32, unavailable: Error) -> Error {
    match code {
        exit_codes::INVALID_ROOT => Error::InvalidFilePath { field: "root" },
        exit_codes::INVALID_PATH => Error::InvalidFilePath { field: "path" },
        exit_codes::NOT_REGULAR => Error::FileNotRegular,
        exit_codes::TOO_LARGE => Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        },
        _ => unavailable,
    }
}
