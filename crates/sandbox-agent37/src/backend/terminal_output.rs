//! Record-aware transcript reads under a bounded long-poll deadline.

use std::time::Duration;

use sandbox_interface::{
    BackendFileContent, BackendOutputRequest, BackendTerminalOutput, Error,
    FILE_TRANSFER_MAX_BYTES, ResourceKind, Result, TERMINAL_OUTPUT_MAX_WAIT, TerminalState,
};
use tokio::time::{Instant, sleep_until};

use crate::{
    runtime::{Attempt, TERMINAL_DOWNLOAD_WINDOW, terminal_storage},
    trusted_runtime::{
        exit_codes::{NOT_FOUND, NOT_REGULAR, TOO_LARGE},
        manifest::Manifest,
    },
};

use super::{
    Agent37SandboxBackend,
    terminal_access::TerminalAccess,
    terminal_identity,
    terminal_record::{Lookup, require_record},
    terminals::validate_transcript_limit,
};

const READ_ALLOWANCE: Duration = Duration::from_secs(5);
const HELPER_RETURN_RESERVE: Duration = Duration::from_millis(100);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Reads a bounded range from the transcript named by the verified terminal record.
pub(super) async fn read(
    backend: &Agent37SandboxBackend,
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
    let identity = terminal_identity::parse(&request.terminal_provider_ref)?;
    if request.provider_log_path != terminal_identity::log_path(&identity) {
        return Err(Error::InvalidFilePath {
            field: "provider_log_path",
        });
    }
    if request.max_bytes > FILE_TRANSFER_MAX_BYTES {
        return Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        });
    }

    let poll_until = Instant::now()
        .checked_add(request.wait)
        .ok_or_else(|| backend.terminal_unavailable())?;
    let completion = poll_until
        .checked_add(READ_ALLOWANCE - HELPER_RETURN_RESERVE)
        .ok_or_else(|| backend.terminal_unavailable())?;
    let access = backend
        .terminal_access(&request.sandbox_provider_ref, completion)
        .await?;
    let lookup = Lookup::existing(&identity);
    let identity_cutoff = Lookup::cutoff(&access)?;
    let identity_attempt = lookup.prepare(&access, identity_cutoff).await?;
    let mut export = Transcript {
        attempt: None,
        path: identity.log_name(),
        offset: request.offset,
        maximum: request.max_bytes.min(TERMINAL_DOWNLOAD_WINDOW),
    };
    let result = poll(
        &access,
        &request,
        &lookup,
        &identity_attempt,
        identity_cutoff,
        &mut export,
        poll_until,
    )
    .await;
    tokio::join!(access.abandon(identity_attempt), async {
        if let Some(attempt) = export.attempt {
            access.abandon(attempt).await;
        }
    });
    result
}

async fn poll(
    access: &TerminalAccess<'_>,
    request: &BackendOutputRequest,
    lookup: &Lookup<'_>,
    identity_attempt: &Attempt,
    mut identity_cutoff: Instant,
    export: &mut Transcript,
    poll_until: Instant,
) -> Result<BackendTerminalOutput> {
    loop {
        let record = require_record(
            lookup
                .read(access, identity_attempt, identity_cutoff)
                .await?,
        )?;
        let content = export.read(access).await?;
        let waiting = record.state == TerminalState::Ready && Instant::now() < poll_until;
        match content {
            Some(content) if !content.bytes.is_empty() || !waiting => {
                let next_offset = request
                    .offset
                    .checked_add(content.bytes.len() as u64)
                    .ok_or_else(|| {
                        Error::internal_message("Agent37 terminal output cursor overflowed")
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
            None if record.state != TerminalState::Ready => {
                return Err(Error::NotFound {
                    resource: ResourceKind::Terminal,
                });
            }
            None if !waiting => {
                return Ok(BackendTerminalOutput {
                    bytes: Vec::new(),
                    next_offset: request.offset,
                    total_size: request.offset,
                    state: record.state,
                    exit_code: None,
                    overflowed: false,
                });
            }
            _ => {}
        }
        sleep_until((Instant::now() + POLL_INTERVAL).min(poll_until)).await;
        identity_cutoff = Lookup::cutoff(access)?;
    }
}

struct Transcript {
    attempt: Option<Attempt>,
    path: String,
    offset: u64,
    maximum: usize,
}

impl Transcript {
    async fn read(&mut self, access: &TerminalAccess<'_>) -> Result<Option<BackendFileContent>> {
        let cutoff = access.cutoff(access.deadline())?;
        let attempt = match &mut self.attempt {
            Some(attempt) => attempt,
            slot @ None => slot.insert(
                access
                    .prepare(
                        Manifest::Read {
                            root: terminal_storage(),
                            path: self.path.clone(),
                            offset: self.offset,
                            max_bytes: self.maximum,
                        },
                        cutoff,
                    )
                    .await?,
            ),
        };
        let output = access.result(attempt.terminal_action("read", None, cutoff).await)?;
        if !output.no_diagnostics() {
            return Err(access.unavailable());
        }
        match (output.exit_code, output.stdout.as_str()) {
            (0, header) => Ok(Some(
                access.result(
                    attempt
                        .download_terminal_export(header, self.offset, self.maximum, cutoff)
                        .await,
                )?,
            )),
            (NOT_FOUND, "") => Ok(None),
            (NOT_REGULAR, _) => Err(Error::FileNotRegular),
            (TOO_LARGE, _) => Err(Error::FileTooLarge {
                limit: FILE_TRANSFER_MAX_BYTES,
            }),
            _ => Err(access.unavailable()),
        }
    }
}
