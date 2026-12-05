//! Validation and runtime access before a bounded process stream.

use futures_util::StreamExt;
use sandbox_interface::{
    BackendStreamProcessRequest, Error, ProcessEventStream, ProcessStreamOutcome, Result,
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
    stream::{self, Completion, LaunchResult, RunEvent, TrustedProcessStream},
};

/// Selects how the two output streams share the requested limits.
pub(crate) enum OutputAccounting {
    /// Each stream uses its own limit.
    Independent,
    /// Both streams also share the stdout limit.
    Combined,
}

/// Selects runtime access separately from output accounting.
pub(crate) struct StreamOptions {
    /// Whether a provider-suspended machine may wake on exec.
    pub(crate) access: AccessPolicy,
    /// How the reader limits output.
    pub(crate) output: OutputAccounting,
}

/// Exposes the shared trusted run as a public process stream.
pub(crate) async fn stream(
    backend: &InstaboxSandboxBackend,
    request: BackendStreamProcessRequest,
    options: StreamOptions,
) -> Result<ProcessEventStream> {
    let events = prepare(backend, request, options).await?;
    Ok(Box::pin(events.map(RunEvent::into_process_event)))
}

/// Prepares a lazy process stream that preserves the private launch result.
pub(crate) async fn prepare(
    backend: &InstaboxSandboxBackend,
    request: BackendStreamProcessRequest,
    options: StreamOptions,
) -> Result<TrustedProcessStream> {
    let origin = Instant::now();
    settings::validate(&request)?;
    let deadline = origin
        .checked_add(request.deadline)
        .ok_or_else(|| Error::internal_message("InstaBox process deadline overflow"))?;
    let Some(access) = backend
        .open_runtime(&request.sandbox_provider_ref, deadline, options.access)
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
        combined: matches!(options.output, OutputAccounting::Combined)
            .then_some(request.stdout_limit),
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

fn expired() -> TrustedProcessStream {
    Box::pin(futures_util::stream::iter([RunEvent::Finished(
        Completion {
            outcome: ProcessStreamOutcome::DeadlineExpired,
            launch: LaunchResult::BeforeRelease(Some(StepError::Expired)),
        },
    )]))
}
