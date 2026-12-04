//! Reads the verified terminal record and downloads its staged transcript range.

use sandbox_interface::{
    BackendFileContent, BackendOutputRequest, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, Result,
    TerminalState,
};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes, manifest::Manifest, staged::ReadResult, terminal_record::TerminalIdentity,
};
use tokio::time::Instant;

use crate::trusted_runtime::attempt::Attempt;

use super::{
    attempt::{TerminalAccess, bounded},
    record,
};

pub(super) async fn read(
    access: &TerminalAccess<'_>,
    identity: &TerminalIdentity,
    request: &BackendOutputRequest,
    wait_end: Instant,
    completion: Instant,
) -> Result<(TerminalState, BackendFileContent)> {
    let cutoff = access.cutoff(completion)?;
    let attempt = access
        .prepare(
            Manifest::TerminalIdentity {
                terminal_id: identity.terminal_id,
                operation_id: None,
                expected: Some(identity.selector.clone()),
                tag_prefix: access.prefix.to_owned(),
            },
            cutoff,
        )
        .await?;
    let mut staging = attempt.abandon_on_drop();
    let result = read_range(access, &attempt, identity, request, wait_end, cutoff).await;
    staging.clean(completion).await;
    result
}

async fn read_range(
    access: &TerminalAccess<'_>,
    attempt: &Attempt,
    identity: &TerminalIdentity,
    request: &BackendOutputRequest,
    wait_end: Instant,
    cutoff: Instant,
) -> Result<(TerminalState, BackendFileContent)> {
    let Ok(command) = attempt.prepare_terminal_read(request.offset, request.max_bytes, wait_end)
    else {
        return Err(access.unavailable());
    };
    let Ok(output) = bounded(cutoff, attempt.run_prepared(command)).await else {
        return Err(access.unavailable());
    };
    let Some(stdout) = output.normal_stdout() else {
        return Err(access.unavailable());
    };
    match (output.exit_code, stdout) {
        (0, _) => (),
        (exit_codes::NOT_FOUND, "") => {
            return Err(Error::NotFound {
                resource: ResourceKind::Terminal,
            });
        }
        (exit_codes::NOT_REGULAR | exit_codes::FAILED, _) => return Err(record::invalid_record()),
        (exit_codes::TOO_LARGE, _) => {
            return Err(Error::FileTooLarge {
                limit: FILE_TRANSFER_MAX_BYTES,
            });
        }
        _ => return Err(access.unavailable()),
    }
    let Some((record_line, header)) = stdout.split_once('\n') else {
        return Err(access.unavailable());
    };
    let state = record::decode(
        access,
        record_line,
        identity.terminal_id,
        None,
        Some(&identity.selector),
    )?
    .state;
    let Ok(result) = ReadResult::decode(
        header.as_bytes(),
        &attempt.id,
        request.offset,
        request.max_bytes,
    ) else {
        return Err(access.unavailable());
    };
    let content = download(access, attempt, result, cutoff).await?;
    Ok((state, content))
}

async fn download(
    access: &TerminalAccess<'_>,
    attempt: &Attempt,
    result: ReadResult,
    cutoff: Instant,
) -> Result<BackendFileContent> {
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
