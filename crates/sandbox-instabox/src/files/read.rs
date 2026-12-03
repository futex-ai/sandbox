//! Ranged regular-file reads through a trusted descriptor and verified staging.

use sandbox_interface::{
    BackendFileContent, BackendReadFileRequest, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind,
    Result,
};
use sandbox_runtime_assets::trusted_runtime::{exit_codes, manifest::Manifest, staged::ReadResult};
use tokio::{sync::oneshot, time::Instant};

use crate::{InstaboxSandboxBackend, trusted_runtime::attempt::Attempt};

use super::{
    attempt::{FILE_BUDGET, prepare},
    validation,
};

/// Reads a bounded file range and cleans the private export after the attempt.
pub(crate) async fn read(
    backend: &InstaboxSandboxBackend,
    request: BackendReadFileRequest,
) -> Result<BackendFileContent> {
    validation::validate(&request.root, &request.path, request.max_bytes)?;
    let deadline = Instant::now() + FILE_BUDGET;
    let manifest = || Manifest::Read {
        root: request.root,
        path: request.path,
        offset: request.offset,
        max_bytes: request.max_bytes,
    };
    let attempt = prepare(backend, &request.sandbox_provider_ref, manifest, deadline).await?;
    let unavailable = backend.runtime_unavailable();
    let (finished, result) = oneshot::channel();
    let _worker = tokio::spawn(async move {
        let result = read_chunks(
            &attempt,
            request.offset,
            request.max_bytes,
            &finished,
            unavailable,
        )
        .await;
        let _ = attempt.cleanup("clean").await;
        let _ = finished.send(result);
    });
    match result.await {
        Ok(result) => result,
        Err(_) => Err(backend.runtime_unavailable()),
    }
}

async fn read_chunks(
    attempt: &Attempt,
    offset: u64,
    maximum: usize,
    finished: &oneshot::Sender<Result<BackendFileContent>>,
    unavailable: Error,
) -> Result<BackendFileContent> {
    if finished.is_closed() {
        return Err(unavailable);
    }
    let Ok(output) = attempt.run("read").await else {
        return Err(unavailable);
    };
    let Some(stdout) = output.normal_stdout() else {
        return Err(unavailable);
    };
    match (output.exit_code, stdout) {
        (0, _) => (),
        (code, "") => return Err(export_error(code, unavailable)),
        _ => return Err(unavailable),
    }
    let Ok(result) = ReadResult::decode(stdout.as_bytes(), &attempt.id, offset, maximum) else {
        return Err(unavailable);
    };
    let mut bytes = Vec::with_capacity(result.selected_bytes());
    for (index, length) in result.chunk_lengths().enumerate() {
        if finished.is_closed() {
            return Err(unavailable);
        }
        let Ok(length) = length else {
            return Err(unavailable);
        };
        let Ok(chunk) = attempt.download_chunk(index, length).await else {
            return Err(unavailable);
        };
        if ReadResult::append_chunk(&mut bytes, chunk, length).is_err() {
            return Err(unavailable);
        }
    }
    match result.finish(bytes) {
        Ok(content) => Ok(content),
        Err(_) => Err(unavailable),
    }
}

fn export_error(code: i32, unavailable: Error) -> Error {
    match code {
        exit_codes::NOT_FOUND => Error::NotFound {
            resource: ResourceKind::File,
        },
        exit_codes::INVALID_ROOT => Error::InvalidFilePath { field: "root" },
        exit_codes::INVALID_PATH => Error::InvalidFilePath { field: "path" },
        exit_codes::NOT_REGULAR => Error::FileNotRegular,
        exit_codes::TOO_LARGE => Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        },
        _ => unavailable,
    }
}
