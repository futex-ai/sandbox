//! Descriptor-bound ranged reads exported only through protected staging chunks.

use std::time::Duration;

use sandbox_interface::{
    BackendFileContent, BackendReadFileRequest, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind,
    Result,
};
use sandbox_runtime_assets::trusted_runtime::{exit_codes, manifest::Manifest};
use tokio::time::Instant;

use crate::{
    runtime::configured::BoatTrustedRuntime,
    trusted_runtime::{attempt::Attempt, staged::read_verified_chunks},
};

use super::validation;

pub(crate) async fn read(
    runtime: &BoatTrustedRuntime,
    request: BackendReadFileRequest,
) -> Result<BackendFileContent> {
    validation::validate(&request.root, &request.path, request.max_bytes)?;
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
    let maximum = request.max_bytes;
    let offset = request.offset;
    let manifest = Manifest::Read {
        root: request.root,
        path: request.path,
        offset,
        max_bytes: maximum,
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
    let result = read_chunks(runtime, &attempt, maximum, offset).await;
    let _ = attempt.cleanup("clean").await;
    result
}

async fn read_chunks(
    runtime: &BoatTrustedRuntime,
    attempt: &Attempt,
    maximum: usize,
    offset: u64,
) -> Result<BackendFileContent> {
    let output = match attempt.run("read").await {
        Ok(output) => output,
        Err(_) => return Err(runtime.unavailable()),
    };
    if !output.normal {
        return Err(runtime.unavailable());
    }
    match output.exit_code {
        Some(0) => {}
        Some(exit_codes::NOT_FOUND) => {
            return Err(Error::NotFound {
                resource: ResourceKind::File,
            });
        }
        Some(exit_codes::INVALID_ROOT) => return Err(Error::InvalidFilePath { field: "root" }),
        Some(exit_codes::NOT_REGULAR) => return Err(Error::FileNotRegular),
        Some(exit_codes::TOO_LARGE) => {
            return Err(Error::FileTooLarge {
                limit: FILE_TRANSFER_MAX_BYTES,
            });
        }
        Some(exit_codes::INVALID_PATH) => return Err(Error::InvalidFilePath { field: "path" }),
        _ => return Err(runtime.unavailable()),
    }
    match read_verified_chunks(attempt, &output.stdout, offset, maximum).await {
        Ok(content) => Ok(content),
        Err(_) => Err(runtime.unavailable()),
    }
}
