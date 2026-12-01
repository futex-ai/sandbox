//! Record-aware reads under one bounded polling deadline.

use std::time::Duration;

use sandbox_interface::{
    BackendOutputRequest, BackendTerminalOutput, Error, ResourceKind, Result,
    TERMINAL_OUTPUT_MAX_WAIT, TerminalState,
};
use tokio::time::{Instant, sleep_until};

use crate::{files::validation, trusted_runtime::layout::LAYOUT};

use super::{
    access_gate::ReservePolicy,
    configured::BoatSandboxBackend,
    terminal_identity::TerminalIdentity,
    terminal_record,
    terminals::{access, tag_prefix, validate_transcript_limit},
};

const READ_ALLOWANCE: Duration = Duration::from_secs(5);
const HELPER_RETURN_RESERVE: Duration = Duration::from_millis(100);
const OUTPUT_POLL_INTERVAL: Duration = Duration::from_millis(250);

pub(super) async fn read(
    backend: &BoatSandboxBackend,
    request: BackendOutputRequest,
) -> Result<BackendTerminalOutput> {
    if request.wait > TERMINAL_OUTPUT_MAX_WAIT {
        return Err(Error::InvalidSeconds {
            field: "wait",
            minimum: 0,
            maximum: TERMINAL_OUTPUT_MAX_WAIT.as_secs(),
        });
    }
    validate_transcript_limit(request.provider_log_limit)?;
    let identity = TerminalIdentity::parse(&request.terminal_provider_ref)?;
    let log_name = identity.log_name();
    if request.provider_log_path != identity.log_path() {
        return Err(Error::InvalidFilePath {
            field: "provider_log_path",
        });
    }
    validation::validate(
        &LAYOUT.terminal_storage_path(),
        &log_name,
        request.max_bytes,
    )?;
    let poll_until = Instant::now() + request.wait;
    let deadline = poll_until + READ_ALLOWANCE;
    let completion = deadline - HELPER_RETURN_RESERVE;
    let access = access(
        backend,
        &request.sandbox_provider_ref,
        completion,
        ReservePolicy::Idle,
    )
    .await?;
    let prefix = tag_prefix(backend);
    loop {
        let record = terminal_record::resolve(&access, &identity, prefix, completion).await?;
        let content = access
            .read_transcript(
                log_name.clone(),
                request.offset,
                request.max_bytes,
                completion,
            )
            .await;
        match content {
            Ok(content) => {
                if !content.bytes.is_empty()
                    || record.state != TerminalState::Ready
                    || Instant::now() >= poll_until
                {
                    let next_offset = request
                        .offset
                        .checked_add(content.bytes.len() as u64)
                        .ok_or_else(|| {
                            Error::internal_message("Boat terminal output cursor overflowed")
                        })?;
                    return Ok(BackendTerminalOutput {
                        bytes: content.bytes,
                        next_offset,
                        total_size: content.total_size,
                        state: record.state,
                        exit_code: None,
                        overflowed: content.total_size >= request.provider_log_limit as u64,
                    });
                }
            }
            Err(Error::NotFound {
                resource: ResourceKind::File,
            }) => {
                if record.state != TerminalState::Ready {
                    return Err(Error::NotFound {
                        resource: ResourceKind::Terminal,
                    });
                }
                if Instant::now() >= poll_until {
                    return Ok(BackendTerminalOutput {
                        bytes: Vec::new(),
                        next_offset: request.offset,
                        total_size: request.offset,
                        state: record.state,
                        exit_code: None,
                        overflowed: false,
                    });
                }
            }
            Err(error) => return Err(error),
        }
        sleep_until((Instant::now() + OUTPUT_POLL_INTERVAL).min(poll_until)).await;
    }
}

#[cfg(test)]
#[path = "_tests_/terminal_output_tests.rs"]
mod terminal_output_tests;
