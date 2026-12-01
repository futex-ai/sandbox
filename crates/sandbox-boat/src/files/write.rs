//! Chunked verified upload and commit-or-revoke replacement reconciliation.

use std::time::Duration;

use sandbox_interface::{BackendWriteFileRequest, Error, FILE_TRANSFER_MAX_BYTES, Result};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes,
    manifest::Manifest,
    staged::{CHUNK_BYTES, StagedPayload},
};
use tokio::time::Instant;

use crate::{runtime::configured::BoatTrustedRuntime, trusted_runtime::attempt::Attempt};

use super::validation;

pub(crate) async fn write(
    runtime: &BoatTrustedRuntime,
    request: BackendWriteFileRequest,
) -> Result<()> {
    validation::validate(&request.root, &request.path, request.bytes.len())?;
    let deadline = Instant::now() + Duration::from_secs(300);
    if runtime
        .access(
            &request.sandbox_provider_ref,
            deadline,
            crate::backend::access_gate::ReservePolicy::Idle,
        )
        .await?
        .is_none()
    {
        return Err(runtime.unavailable());
    }
    let manifest = Manifest::Write {
        root: request.root,
        path: request.path,
        payload: StagedPayload::new(&request.bytes),
        retain_fence: true,
    };
    let attempt = match Attempt::prepare(
        runtime.api.clone(),
        request.sandbox_provider_ref.as_str().to_owned(),
        runtime.config.workload_user().to_owned(),
        manifest,
        deadline,
    )
    .await
    {
        Ok(attempt) => attempt,
        Err(_) => return Err(runtime.unavailable()),
    };
    for (index, chunk) in request.bytes.chunks(CHUNK_BYTES).enumerate() {
        let upload = attempt
            .api
            .upload(
                &attempt.sandbox,
                attempt.path(&format!("chunk-{index}")),
                chunk.to_vec(),
                attempt.remaining().unwrap_or_default(),
            )
            .await;
        if upload.is_err() {
            let _ = attempt.cleanup("reconcile-resolved").await;
            let _ = attempt.cleanup("clean").await;
            return Err(runtime.unavailable());
        }
    }
    let assembled = attempt.run("assemble").await;
    if !assembled
        .as_ref()
        .is_ok_and(BoatTrustedRuntime::helper_succeeded)
    {
        let _ = attempt.cleanup("reconcile-resolved").await;
        let _ = attempt.cleanup("clean").await;
        return Err(runtime.unavailable());
    }
    let written = attempt.run("write").await;
    if written
        .as_ref()
        .is_ok_and(BoatTrustedRuntime::helper_succeeded)
    {
        let _ = attempt.cleanup("clean").await;
        return Ok(());
    }
    let precommit = written
        .as_ref()
        .ok()
        .filter(|output| output.normal)
        .and_then(|output| output.exit_code)
        .filter(|code| {
            matches!(
                *code,
                exit_codes::INVALID_ROOT
                    ..=exit_codes::INVALID_PATH
                        | exit_codes::WRITE_REVOKED
                        | exit_codes::STAGED_PAYLOAD_INVALID
            )
        });
    let action = if precommit.is_some() {
        "reconcile-resolved"
    } else {
        "reconcile"
    };
    let cleanup = attempt.cleanup(action).await;
    if let Ok(output) = cleanup {
        if output.normal && output.exit_code == Some(exit_codes::WRITE_COMMITTED) {
            let _ = attempt.cleanup("clean").await;
            return Ok(());
        }
        if output.normal && output.exit_code == Some(0) {
            let _ = attempt.cleanup("clean").await;
            return Err(rejected(runtime, precommit));
        }
    }
    if precommit.is_some() {
        return Err(rejected(runtime, precommit));
    }
    Err(Error::FileWriteUnconfirmed)
}

fn rejected(runtime: &BoatTrustedRuntime, code: Option<i32>) -> Error {
    match code {
        Some(exit_codes::INVALID_ROOT) => Error::InvalidFilePath { field: "root" },
        Some(exit_codes::NOT_REGULAR) => Error::FileNotRegular,
        Some(exit_codes::TOO_LARGE) => Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        },
        Some(exit_codes::INVALID_PATH) => Error::InvalidFilePath { field: "path" },
        _ => runtime.unavailable(),
    }
}
