//! Ranged regular-file reads through a trusted descriptor and verified staging.

use sandbox_interface::{
    BackendFileContent, BackendReadFileRequest, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind,
    Result,
};
use sandbox_runtime_assets::trusted_runtime::{exit_codes, manifest::Manifest, staged::ReadResult};
use tokio::time::Instant;

use crate::{InstaboxSandboxBackend, runtime::exec::ExecResult, trusted_runtime::attempt::Attempt};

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
    let result = read_chunks(backend, &attempt, request.offset, request.max_bytes).await;
    let _ = attempt.cleanup("clean").await;
    result
}

async fn read_chunks(
    backend: &InstaboxSandboxBackend,
    attempt: &Attempt,
    offset: u64,
    maximum: usize,
) -> Result<BackendFileContent> {
    let Ok(output) = attempt.run("read").await else {
        return Err(backend.runtime_unavailable());
    };
    let stdout = export_header(backend, &output)?;
    let Ok(result) = ReadResult::decode(stdout.as_bytes(), &attempt.id, offset, maximum) else {
        return Err(backend.runtime_unavailable());
    };
    let mut bytes = Vec::with_capacity(result.selected_bytes());
    for (index, length) in result.chunk_lengths().enumerate() {
        let Ok(length) = length else {
            return Err(backend.runtime_unavailable());
        };
        let Ok(chunk) = attempt.download_chunk(index, length).await else {
            return Err(backend.runtime_unavailable());
        };
        if ReadResult::append_chunk(&mut bytes, chunk, length).is_err() {
            return Err(backend.runtime_unavailable());
        }
    }
    match result.finish(bytes) {
        Ok(content) => Ok(content),
        Err(_) => Err(backend.runtime_unavailable()),
    }
}

fn export_header<'a>(backend: &InstaboxSandboxBackend, output: &'a ExecResult) -> Result<&'a str> {
    let Some(stdout) = output.normal_stdout() else {
        return Err(backend.runtime_unavailable());
    };
    match (output.exit_code, stdout) {
        (0, stdout) => Ok(stdout),
        (exit_codes::NOT_FOUND, "") => Err(Error::NotFound {
            resource: ResourceKind::File,
        }),
        (exit_codes::INVALID_ROOT, "") => Err(Error::InvalidFilePath { field: "root" }),
        (exit_codes::INVALID_PATH, "") => Err(Error::InvalidFilePath { field: "path" }),
        (exit_codes::NOT_REGULAR, "") => Err(Error::FileNotRegular),
        (exit_codes::TOO_LARGE, "") => Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        }),
        _ => Err(backend.runtime_unavailable()),
    }
}
