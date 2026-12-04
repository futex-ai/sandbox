//! Exports the terminal log through the digest-verified file chunk path.

use sandbox_interface::{BackendFileContent, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, Result};
use sandbox_runtime_assets::trusted_runtime::{exit_codes, manifest::Manifest, staged::ReadResult};
use tokio::time::Instant;

use crate::trusted_runtime::attempt::Attempt;

use super::attempt::{TerminalAccess, bounded, step_error};

pub(super) async fn read(
    access: &TerminalAccess<'_>,
    path: &str,
    offset: u64,
    maximum: usize,
    completion: Instant,
) -> Result<BackendFileContent> {
    let cutoff = access.cutoff(completion)?;
    let attempt = access
        .prepare(
            Manifest::Read {
                root: access.layout()?.terminal_storage_path(),
                path: path.to_owned(),
                offset,
                max_bytes: maximum,
            },
            cutoff,
        )
        .await?;
    let mut staging = attempt.abandon_on_drop();
    let result = read_chunks(&attempt, offset, maximum, cutoff, access).await;
    staging.clean(completion).await;
    result
}

async fn read_chunks(
    attempt: &Attempt,
    offset: u64,
    maximum: usize,
    cutoff: Instant,
    access: &TerminalAccess<'_>,
) -> Result<BackendFileContent> {
    let output = match bounded(cutoff, attempt.run("read")).await {
        Ok(output) => output,
        Err(error) => return Err(step_error(error, access.unavailable())),
    };
    let Some(stdout) = output.normal_stdout() else {
        return Err(access.unavailable());
    };
    match (output.exit_code, stdout) {
        (0, _) => (),
        (exit_codes::NOT_FOUND, "") => {
            return Err(Error::NotFound {
                resource: ResourceKind::File,
            });
        }
        (exit_codes::NOT_REGULAR, _) => return Err(Error::FileNotRegular),
        (exit_codes::TOO_LARGE, _) => {
            return Err(Error::FileTooLarge {
                limit: FILE_TRANSFER_MAX_BYTES,
            });
        }
        _ => return Err(access.unavailable()),
    }
    let Ok(result) = ReadResult::decode(stdout.as_bytes(), &attempt.id, offset, maximum) else {
        return Err(access.unavailable());
    };
    let mut bytes = Vec::with_capacity(result.selected_bytes());
    for (index, length) in result.chunk_lengths().enumerate() {
        let Ok(length) = length else {
            return Err(access.unavailable());
        };
        let Ok(chunk) = bounded(cutoff, attempt.download_chunk(index, length)).await else {
            return Err(access.unavailable());
        };
        if ReadResult::append_chunk(&mut bytes, chunk, length).is_err() {
            return Err(access.unavailable());
        }
    }
    match result.finish(bytes) {
        Ok(content) => Ok(content),
        Err(_) => Err(access.unavailable()),
    }
}
