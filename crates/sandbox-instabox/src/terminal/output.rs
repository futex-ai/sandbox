//! One record-aware identity wait followed by a verified transcript export.

use std::time::Duration;

use sandbox_interface::{
    BackendOutputRequest, BackendTerminalOutput, Error, ResourceKind, Result,
    TERMINAL_OUTPUT_MAX_WAIT, TerminalState,
};
use tokio::time::{Instant, sleep_until};

use crate::{InstaboxSandboxBackend, files::validation, trusted_runtime::layout::STATE};

use super::{
    attempt::TerminalAccess,
    create::validate_transcript_limit,
    identity,
    record::{self, OutputWait},
    transcript,
};

const READ_ALLOWANCE: Duration = Duration::from_secs(5);
const HELPER_RETURN_RESERVE: Duration = Duration::from_millis(100);
// Share the existing read allowance with transcript export after the identity exec.
const TRANSCRIPT_RESERVE: Duration = Duration::from_secs(1);
const OUTPUT_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Reads one bounded range, waiting for transcript growth when requested.
pub(crate) async fn read(
    backend: &InstaboxSandboxBackend,
    request: BackendOutputRequest,
    prefix: &str,
) -> Result<BackendTerminalOutput> {
    if request.wait > TERMINAL_OUTPUT_MAX_WAIT {
        return Err(Error::InvalidSeconds {
            field: "wait",
            minimum: 0,
            maximum: TERMINAL_OUTPUT_MAX_WAIT.as_secs(),
        });
    }
    validate_transcript_limit(request.provider_log_limit)?;
    let identity = identity::parse(&request.terminal_provider_ref)?;
    let log_name = identity.log_name();
    let storage = format!("{STATE}/terminals");
    if request.provider_log_path != format!("{storage}/{log_name}") {
        return Err(Error::InvalidFilePath {
            field: "provider_log_path",
        });
    }
    validation::validate(&storage, &log_name, request.max_bytes)?;

    let poll_until = Instant::now() + request.wait;
    let completion = poll_until + READ_ALLOWANCE - HELPER_RETURN_RESERVE;
    let identity_completion = completion - TRANSCRIPT_RESERVE;
    let access = TerminalAccess::open(
        backend,
        &request.sandbox_provider_ref,
        prefix,
        identity_completion,
    )
    .await?;
    loop {
        let wait = (Instant::now() < poll_until).then_some(OutputWait {
            offset: request.offset,
            poll_until,
        });
        let record = record::resolve(&access, &identity, identity_completion, wait).await?;
        let content = transcript::read(
            &access,
            &log_name,
            request.offset,
            request.max_bytes,
            completion,
        )
        .await;
        match content {
            Ok(content) => {
                if content.total_size > request.offset
                    || record.state != TerminalState::Ready
                    || Instant::now() >= poll_until
                {
                    let next_offset = request
                        .offset
                        .checked_add(content.bytes.len() as u64)
                        .ok_or_else(|| {
                            Error::internal_message("InstaBox terminal output cursor overflowed")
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
