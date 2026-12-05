//! Terminal creation and recovery by a durable operation and record.

use std::time::Duration;

use sandbox_interface::{
    BackendTerminal, BackendTerminalCreateRequest, Error, FILE_TRANSFER_MAX_BYTES, Result,
};
use sandbox_runtime_assets::trusted_runtime::{manifest::Manifest, terminal_record::terminal_tag};
use tokio::time::{Instant, sleep_until};

use crate::InstaboxSandboxBackend;

use super::{
    attempt::{COMMAND_BUDGET, TerminalAccess},
    record::{self, IDENTITY_READ_LIMIT, Query},
};

// Poll again after 100 ms. The post-launch window has 20 s - 6 s reserve before
// the cutoff, which fits about one 12 s record read at provider exec latency.
const RECORD_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Starts one supervisor and returns only a verified record.
pub(crate) async fn create(
    backend: &InstaboxSandboxBackend,
    request: BackendTerminalCreateRequest,
    prefix: &str,
) -> Result<BackendTerminal> {
    validate_transcript_limit(request.provider_log_limit)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access =
        TerminalAccess::open(backend, &request.sandbox_provider_ref, prefix, completion).await?;
    let id = request.terminal_id;
    let operation = request.operation_id;
    if let Some(record) = record::read(&access, Query::Creation(id, operation), completion).await? {
        return access.terminal(record);
    }
    access
        .launch(
            Manifest::TerminalSupervise {
                terminal_id: id,
                operation_id: operation,
                log_limit: request.provider_log_limit,
                cwd: request.cwd,
                tag_prefix: prefix.to_owned(),
            },
            &terminal_tag(prefix, id),
            completion,
        )
        .await?;

    let completion = completion.min(Instant::now() + IDENTITY_READ_LIMIT);
    let cutoff = access.cutoff(completion)?;
    loop {
        if let Some(record) =
            record::read(&access, Query::Creation(id, operation), completion).await?
        {
            return access.terminal(record);
        }
        let poll = Instant::now() + RECORD_POLL_INTERVAL;
        if poll >= cutoff {
            return Err(access.unavailable());
        }
        sleep_until(poll).await;
    }
}

/// Reads a matching terminal record without starting a supervisor.
pub(crate) async fn recover(
    backend: &InstaboxSandboxBackend,
    request: BackendTerminalCreateRequest,
    prefix: &str,
) -> Result<Option<BackendTerminal>> {
    validate_transcript_limit(request.provider_log_limit)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access =
        TerminalAccess::open(backend, &request.sandbox_provider_ref, prefix, completion).await?;
    record::read(
        &access,
        Query::Creation(request.terminal_id, request.operation_id),
        completion,
    )
    .await?
    .map(|record| access.terminal(record))
    .transpose()
}

pub(super) fn validate_transcript_limit(limit: usize) -> Result<()> {
    if limit > FILE_TRANSFER_MAX_BYTES {
        return Err(Error::InvalidLength {
            field: "provider_log_limit",
            minimum: 0,
            maximum: FILE_TRANSFER_MAX_BYTES,
        });
    }
    Ok(())
}
