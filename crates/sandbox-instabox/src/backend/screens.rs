//! Template screen operations over the InstaBox trusted runtime.

use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use futures_util::StreamExt;
use sandbox_interface::{
    BackendEnsureScreenStackRequest, BackendResizeScreenStackRequest, BackendRunProcessRequest,
    BackendStreamProcessRequest, Error, ProcessStreamEvent, ProcessStreamOutcome, ProviderRef,
    Result, SandboxProcessOutput, SandboxScreens, ScreenStackOutcome, ScreenViewportSize,
};
use sandbox_runtime_assets::trusted_runtime::screen_resize::{self, Outcome};
use tokio::time::Instant;

use crate::{
    process::{
        collected,
        execution::{self, OutputAccounting, StreamOptions},
        stream::{Completion, LaunchResult, RunEvent, TrustedProcessStream},
    },
    trusted_runtime::budget::preparation_error,
};

use super::{access_gate::AccessPolicy, configured::InstaboxSandboxBackend};

const STDOUT_LIMIT: usize = 4096;
const STDERR_LIMIT: usize = 64 * 1024;
const ENSURE_TIMEOUT: Duration = Duration::from_secs(300);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
const TERMINATION_ALLOWANCE: Duration = Duration::from_secs(3);
const MINIMUM_EXECUTION: Duration = Duration::from_millis(1);

#[async_trait]
impl SandboxScreens for InstaboxSandboxBackend {
    async fn ensure_screen_stack(
        &self,
        request: BackendEnsureScreenStackRequest,
    ) -> Result<ScreenStackOutcome> {
        let sandbox = request.sandbox_provider_ref;
        let output = run_helper(self, sandbox.clone(), "ensure", ENSURE_TIMEOUT).await?;
        if !succeeded(&output) {
            return Err(self.runtime_unavailable());
        }
        let capabilities = run_helper(self, sandbox, "capabilities", COMMAND_TIMEOUT)
            .await
            .ok()
            .filter(succeeded)
            .map(|output| screen_resize::capabilities(&output.stdout))
            .unwrap_or_default();
        Ok(ScreenStackOutcome::Ready { capabilities })
    }

    async fn resize_screen_stack(
        &self,
        request: BackendResizeScreenStackRequest,
    ) -> Result<ScreenViewportSize> {
        resize(self, request).await
    }
}

async fn run_helper(
    backend: &InstaboxSandboxBackend,
    sandbox_provider_ref: ProviderRef,
    action: &str,
    deadline: Duration,
) -> Result<SandboxProcessOutput> {
    collected::run(
        backend,
        BackendRunProcessRequest {
            sandbox_provider_ref,
            command: helper_path(backend).to_owned(),
            args: vec![action.to_owned()],
            cwd: None,
            envs: Default::default(),
            stdout_limit: STDOUT_LIMIT,
            stderr_limit: STDERR_LIMIT,
            deadline,
        },
    )
    .await
}

fn succeeded(output: &SandboxProcessOutput) -> bool {
    output.exited
        && output.exit_code == Some(0)
        && !output.stdout_overflowed
        && !output.stderr_overflowed
}

/// Refuses launch when less than 1 ms of execution time remains after preparation.
/// The resize supervisor starts its timer just before it starts the helper.
/// Access, preparation, and launch can consume part of the termination allowance.
async fn resize(
    backend: &InstaboxSandboxBackend,
    request: BackendResizeScreenStackRequest,
) -> Result<ScreenViewportSize> {
    let start = Instant::now();
    let (deadline, access) = match request.deadline_at.map(SystemTime::from) {
        Some(deadline) => (
            deadline
                .duration_since(SystemTime::now())
                .unwrap_or_default()
                .min(COMMAND_TIMEOUT + TERMINATION_ALLOWANCE),
            AccessPolicy::ReadyOnly,
        ),
        None => (COMMAND_TIMEOUT, AccessPolicy::WakeOnUse),
    };
    let execution = deadline
        .checked_sub(TERMINATION_ALLOWANCE)
        .filter(|remaining| *remaining >= MINIMUM_EXECUTION)
        .ok_or_else(|| backend.runtime_unavailable())?;
    let dispatch_deadline = start + execution;
    let viewport = request.viewport;
    let events = execution::prepare(
        backend,
        BackendStreamProcessRequest {
            sandbox_provider_ref: request.sandbox_provider_ref,
            command: screen_resize::SUPERVISOR_PROGRAM.to_owned(),
            args: screen_resize::supervisor_arguments(execution, helper_path(backend), viewport),
            cwd: None,
            envs: Default::default(),
            stdout_limit: STDOUT_LIMIT,
            stderr_limit: STDERR_LIMIT,
            deadline,
            idle_timeout: deadline,
        },
        StreamOptions {
            access,
            output: OutputAccounting::Independent,
        },
    )
    .await?;

    if dispatch_deadline.saturating_duration_since(Instant::now()) < MINIMUM_EXECUTION {
        return Err(backend.runtime_unavailable());
    }
    resize_result(backend, viewport, events).await
}

/// Uses the supervisor's exit only after the trusted stream confirms completion.
async fn resize_result(
    backend: &InstaboxSandboxBackend,
    viewport: ScreenViewportSize,
    mut events: TrustedProcessStream,
) -> Result<ScreenViewportSize> {
    let mut stdout = Vec::new();
    let mut normal_exit = None;
    while let Some(event) = events.next().await {
        match event {
            RunEvent::Event(ProcessStreamEvent::Stdout(bytes)) => stdout.extend(bytes),
            RunEvent::Event(ProcessStreamEvent::Exited { exit_code, exited }) => {
                normal_exit = exited.then_some(exit_code);
            }
            RunEvent::Finished(Completion { outcome, launch }) => match launch {
                LaunchResult::BeforeRelease(Some(error)) => {
                    return Err(preparation_error(backend, error));
                }
                LaunchResult::BeforeRelease(None) => return Err(backend.runtime_unavailable()),
                LaunchResult::ReleaseRefused(error) => {
                    return Err(preparation_error(backend, error));
                }
                LaunchResult::MayHaveStarted => {
                    if outcome != ProcessStreamOutcome::Completed {
                        break;
                    }
                    return match screen_resize::classify(normal_exit, viewport, &stdout) {
                        Outcome::Acknowledged => Ok(viewport),
                        Outcome::InvalidAcknowledgment
                        | Outcome::HelperFailed
                        | Outcome::GroupStopped => Err(backend.runtime_unavailable()),
                        Outcome::Unconfirmed => Err(Error::ScreenViewportResizeUnconfirmed),
                    };
                }
            },
            RunEvent::Event(_) => {}
        }
    }
    Err(Error::ScreenViewportResizeUnconfirmed)
}

fn helper_path(backend: &InstaboxSandboxBackend) -> &str {
    backend.config.runtime_conventions().screen_helper_path()
}
