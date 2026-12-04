//! Validation and runtime access before a bounded process stream.

use sandbox_interface::{
    BackendStreamProcessRequest, Error, ProcessEventStream, ProcessStreamEvent,
    ProcessStreamOutcome, Result,
};
use sandbox_runtime_assets::trusted_runtime::manifest::Manifest;
use tokio::time::Instant;

use crate::{
    InstaboxSandboxBackend,
    backend::access_gate::AccessPolicy,
    trusted_runtime::{
        attempt::Attempt,
        budget::{StepError, preparation_error},
    },
};

use super::{
    settings::{self, Settings},
    stream,
};

/// Selects delivery and output accounting for the public process call.
pub(crate) enum ProcessMode {
    /// Incremental events and independent output limits.
    Streaming,
    /// Collected results and independent output limits.
    Collected,
    /// Stateless results with a combined output limit.
    ReadOnly,
}

/// Prepares the same trusted attempt for all process modes.
pub(crate) async fn stream(
    backend: &InstaboxSandboxBackend,
    request: BackendStreamProcessRequest,
    mode: ProcessMode,
) -> Result<ProcessEventStream> {
    let origin = Instant::now();
    settings::validate(&request)?;
    let deadline = origin
        .checked_add(request.deadline)
        .ok_or_else(|| Error::internal_message("InstaBox process deadline overflow"))?;
    let policy = match mode {
        ProcessMode::ReadOnly => AccessPolicy::ReadyOnly,
        ProcessMode::Collected | ProcessMode::Streaming => AccessPolicy::WakeOnUse,
    };
    let Some(access) = backend
        .open_runtime(&request.sandbox_provider_ref, deadline, policy)
        .await?
    else {
        return Ok(expired());
    };
    let Some(transport) = backend.runtime.clone() else {
        return Err(backend.runtime_unavailable());
    };
    let settings = Settings {
        deadline,
        idle_timeout: request.idle_timeout,
        stdout: request.stdout_limit,
        stderr: request.stderr_limit,
        combined: matches!(mode, ProcessMode::ReadOnly).then_some(request.stdout_limit),
    };
    let manifest = Manifest::Process {
        command: request.command,
        args: request.args,
        cwd: request.cwd,
        envs: request.envs,
        timeout_ms: request.deadline.as_millis() as u64,
    };
    let attempt = match Attempt::prepare(
        transport,
        access.machine,
        access.controller,
        manifest,
        deadline,
    )
    .await
    {
        Ok(attempt) => attempt,
        Err(StepError::Expired) => return Ok(expired()),
        Err(error) => return Err(preparation_error(backend, error)),
    };
    Ok(stream::events(attempt, settings))
}

fn expired() -> ProcessEventStream {
    Box::pin(futures_util::stream::iter([ProcessStreamEvent::Outcome(
        ProcessStreamOutcome::DeadlineExpired,
    )]))
}
