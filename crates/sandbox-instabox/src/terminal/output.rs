//! Bounded terminal reads from one verified identity and transcript.

use std::time::Duration;

use sandbox_interface::{
    BackendOutputRequest, BackendTerminalOutput, Error, Result, TERMINAL_OUTPUT_MAX_WAIT,
};
use tokio::time::Instant;

use crate::{InstaboxSandboxBackend, files::validation, trusted_runtime::layout::STATE};

use super::{attempt::TerminalAccess, create::validate_transcript_limit, identity, transcript};

// Allow 6 s for the bootstrap exec + 3 s for the read helper + 6 s cleanup
// reserve + 5 s for chunk downloads and margin. With a wait, the same allowance
// covers the helper reply arriving about 3 s after the wait ends.
const READ_ALLOWANCE: Duration = Duration::from_secs(20);
// Keep 100 ms of the allowance for the caller to receive the result, as on Boat.
const HELPER_RETURN_RESERVE: Duration = Duration::from_millis(100);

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

    let wait_end = Instant::now() + request.wait;
    let completion = wait_end + READ_ALLOWANCE - HELPER_RETURN_RESERVE;
    let access =
        TerminalAccess::open(backend, &request.sandbox_provider_ref, prefix, completion).await?;
    let (state, content) =
        transcript::read(&access, &identity, &request, wait_end, completion).await?;
    let next_offset = request
        .offset
        .checked_add(content.bytes.len() as u64)
        .ok_or_else(|| Error::internal_message("InstaBox terminal output cursor overflowed"))?;
    Ok(BackendTerminalOutput {
        bytes: content.bytes,
        next_offset,
        total_size: content.total_size,
        state,
        exit_code: None,
        overflowed: content.total_size >= request.provider_log_limit as u64,
    })
}

#[cfg(test)]
#[path = "_tests_/terminal_output_tests.rs"]
mod terminal_output_tests;
