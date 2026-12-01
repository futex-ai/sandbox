//! Validate before access and prepare an immutable direct-argv attempt.

use sandbox_interface::{
    BackendStreamProcessRequest, Error, ProcessEventStream, ProcessStreamEvent,
    ProcessStreamOutcome, Result,
};
use sandbox_runtime_assets::trusted_runtime::manifest::Manifest;
use tokio::time::Instant;

use crate::{
    runtime::configured::BoatTrustedRuntime,
    trusted_runtime::{attempt::Attempt, budget::StepError},
};

use super::{
    settings::{self, Settings},
    stream,
};

/// Selects the limits and lifetime policy of the public process call.
pub(crate) enum ProcessMode {
    /// The deadline can lengthen the provider TTL.
    Streaming,
    /// Standard idle TTL with separate output limits.
    Collected,
    /// Standard idle TTL with a combined output limit.
    ReadOnly,
}

pub(crate) async fn stream(
    runtime: &BoatTrustedRuntime,
    request: BackendStreamProcessRequest,
    mode: ProcessMode,
) -> Result<ProcessEventStream> {
    let origin = Instant::now();
    settings::validate(&request)?;
    let deadline = origin
        .checked_add(request.deadline)
        .ok_or_else(|| Error::internal_message("Boat process deadline overflow"))?;
    let reservation = match mode {
        ProcessMode::Streaming => {
            crate::backend::access_gate::ReservePolicy::Stream(request.deadline)
        }
        ProcessMode::Collected | ProcessMode::ReadOnly => {
            crate::backend::access_gate::ReservePolicy::Idle
        }
    };
    if runtime
        .access(&request.sandbox_provider_ref, deadline, reservation)
        .await?
        .is_none()
    {
        return Ok(expired());
    }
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
    let prepare = Attempt::prepare(
        runtime.api.clone(),
        request.sandbox_provider_ref.as_str().to_owned(),
        runtime.config.workload_user().to_owned(),
        manifest,
        deadline,
    );
    let attempt = match tokio::time::timeout_at(deadline, prepare).await {
        Ok(Ok(attempt)) => attempt,
        Ok(Err(StepError::Failed(_))) => return Err(runtime.unavailable()),
        Ok(Err(StepError::Expired)) | Err(_) => return Ok(expired()),
    };
    Ok(stream::events(attempt, settings))
}

fn expired() -> ProcessEventStream {
    Box::pin(futures_util::stream::iter([ProcessStreamEvent::Outcome(
        ProcessStreamOutcome::DeadlineExpired,
    )]))
}
