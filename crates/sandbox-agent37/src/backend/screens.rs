//! Screen stack operations through the trusted workload process path.

use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use futures_util::StreamExt;
use sandbox_interface::{
    BackendEnsureScreenStackRequest, BackendResizeScreenStackRequest, BackendRunProcessRequest,
    BackendStreamProcessRequest, Error, ProcessEventStream, ProcessStreamEvent,
    ProcessStreamOutcome, ProviderRef, Result, SCREEN_VIEWPORT_MAX_HEIGHT,
    SCREEN_VIEWPORT_MAX_PIXELS, SCREEN_VIEWPORT_MAX_WIDTH, SCREEN_VIEWPORT_MIN_HEIGHT,
    SCREEN_VIEWPORT_MIN_WIDTH, SandboxProcessOutput, SandboxProcesses, SandboxScreens,
    ScreenStackCapabilities, ScreenStackOutcome, ScreenViewportSize,
};
use serde::Deserialize;
use tokio::time::{Instant, timeout_at};

use crate::{
    error::Error as AdapterError,
    process::{self, Mode, Settings},
    runtime::Attempt,
    trusted_runtime::screen_resize,
};

use super::Agent37SandboxBackend;

const STDOUT_LIMIT: usize = 4096;
const STDERR_LIMIT: usize = 64 * 1024;
const ENSURE_TIMEOUT: Duration = Duration::from_secs(300);
const CAPABILITY_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_EXECUTION: Duration = Duration::from_secs(15);
const SETUP_ALLOWANCE: Duration = Duration::from_secs(15);
const REPORT_ALLOWANCE: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
#[serde(untagged)]
enum CapabilityEnvelope {
    Object {
        version: u32,
        features: CapabilityFeatures,
        viewport: CapabilityViewport,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CapabilityFeatures {
    Object { dynamic_resize: bool },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CapabilityViewport {
    Object {
        min_width: u32,
        max_width: u32,
        min_height: u32,
        max_height: u32,
        max_pixels: u64,
    },
}

#[async_trait]
impl SandboxScreens for Agent37SandboxBackend {
    async fn ensure_screen_stack(
        &self,
        request: BackendEnsureScreenStackRequest,
    ) -> Result<ScreenStackOutcome> {
        let reference = request.sandbox_provider_ref;
        let output = self
            .run_screen_helper(reference.clone(), "ensure", ENSURE_TIMEOUT)
            .await?;
        if !succeeded(&output) {
            return Err(self.failure(AdapterError::Unavailable));
        }
        let capabilities = self.screen_capabilities(reference).await;
        Ok(ScreenStackOutcome::Ready { capabilities })
    }

    async fn resize_screen_stack(
        &self,
        request: BackendResizeScreenStackRequest,
    ) -> Result<ScreenViewportSize> {
        let unavailable = || self.failure(AdapterError::Unavailable);
        let setup_and_report = SETUP_ALLOWANCE + REPORT_ALLOWANCE;
        let max_outer = MAX_EXECUTION + setup_and_report;
        let outer = match request.deadline_at.map(SystemTime::from) {
            Some(deadline) => match deadline.duration_since(SystemTime::now()) {
                Ok(remaining) => remaining.min(max_outer),
                Err(_) => return Err(unavailable()),
            },
            None => max_outer,
        };
        let execution = outer
            .checked_sub(setup_and_report)
            .filter(|budget| *budget >= Duration::from_millis(1))
            .ok_or_else(unavailable)?
            .min(MAX_EXECUTION);
        let outer_deadline = Instant::now() + outer;

        let viewport = request.viewport;
        let helper = self.config.runtime_conventions().screen_helper_path();
        let process = self.resize_stream(
            BackendStreamProcessRequest {
                sandbox_provider_ref: request.sandbox_provider_ref,
                command: screen_resize::SUPERVISOR_PROGRAM.to_owned(),
                args: screen_resize::supervisor_arguments(execution, helper, viewport),
                cwd: None,
                envs: Default::default(),
                stdout_limit: STDOUT_LIMIT,
                stderr_limit: STDERR_LIMIT,
                deadline: outer,
                idle_timeout: outer,
            },
            request.deadline_at.is_some(),
        );
        let events = match timeout_at(outer_deadline, process).await {
            Ok(result) => result?,
            Err(_) => return Err(unavailable()),
        };

        if outer_deadline.saturating_duration_since(Instant::now()) < execution + REPORT_ALLOWANCE {
            return Err(unavailable());
        }

        match timeout_at(outer_deadline, resize_result(self, viewport, events)).await {
            Ok(result) if Instant::now() < outer_deadline => result,
            _ => Err(Error::ScreenViewportResizeUnconfirmed),
        }
    }
}

impl Agent37SandboxBackend {
    async fn resize_stream(
        &self,
        request: BackendStreamProcessRequest,
        read_only: bool,
    ) -> Result<ProcessEventStream> {
        let origin = Instant::now();
        let mode = Mode::Stream;
        process::validate(&request, mode)?;
        let deadline = origin
            .checked_add(request.deadline)
            .ok_or_else(|| Error::internal_message("Agent37 process deadline overflow"))?;
        if Instant::now() >= deadline {
            return Ok(process::expired());
        }
        let Some(access) = self
            .runtime_access(&request.sandbox_provider_ref, deadline, read_only)
            .await?
        else {
            return Ok(process::expired());
        };
        let settings = Settings::new(&request, mode, access.deadline);
        let manifest = process::manifest(request, access.workspace.clone(), access.deadline);
        let attempt = Attempt::prepare(
            self.exec.clone(),
            access.target,
            self.config.runtime_conventions(),
            access.workspace,
            manifest,
            access.deadline,
        )
        .await;
        match attempt {
            Ok(attempt) => self.result(process::events(attempt, settings)),
            Err(AdapterError::DeadlineExpired) => Ok(process::expired()),
            Err(error) => Err(self.failure(error)),
        }
    }

    async fn run_screen_helper(
        &self,
        sandbox_provider_ref: ProviderRef,
        action: &str,
        deadline: Duration,
    ) -> Result<SandboxProcessOutput> {
        self.run_process(BackendRunProcessRequest {
            sandbox_provider_ref,
            command: self
                .config
                .runtime_conventions()
                .screen_helper_path()
                .to_owned(),
            args: vec![action.to_owned()],
            cwd: None,
            envs: Default::default(),
            stdout_limit: STDOUT_LIMIT,
            stderr_limit: STDERR_LIMIT,
            deadline,
        })
        .await
    }

    async fn screen_capabilities(&self, reference: ProviderRef) -> ScreenStackCapabilities {
        let Ok(output) = self
            .run_screen_helper(reference, "capabilities", CAPABILITY_TIMEOUT)
            .await
        else {
            return ScreenStackCapabilities::default();
        };
        ScreenStackCapabilities {
            dynamic_resize: succeeded(&output)
                && matches!(
                    serde_json::from_slice::<CapabilityEnvelope>(&output.stdout),
                    Ok(CapabilityEnvelope::Object {
                        version: 1,
                        features: CapabilityFeatures::Object {
                            dynamic_resize: true
                        },
                        viewport: CapabilityViewport::Object {
                            min_width: SCREEN_VIEWPORT_MIN_WIDTH,
                            max_width: SCREEN_VIEWPORT_MAX_WIDTH,
                            min_height: SCREEN_VIEWPORT_MIN_HEIGHT,
                            max_height: SCREEN_VIEWPORT_MAX_HEIGHT,
                            max_pixels: SCREEN_VIEWPORT_MAX_PIXELS,
                        },
                    })
                ),
        }
    }
}

fn succeeded(output: &SandboxProcessOutput) -> bool {
    output.exited
        && output.exit_code == Some(0)
        && !output.stdout_overflowed
        && !output.stderr_overflowed
}

async fn resize_result(
    backend: &Agent37SandboxBackend,
    viewport: ScreenViewportSize,
    mut events: ProcessEventStream,
) -> Result<ScreenViewportSize> {
    let mut stdout = Vec::new();
    let mut normal_exit = None;
    while let Some(event) = events.next().await {
        match event {
            ProcessStreamEvent::Stdout(bytes) => stdout.extend(bytes),
            ProcessStreamEvent::Exited { exit_code, exited } => {
                normal_exit = exited.then_some(exit_code);
            }
            ProcessStreamEvent::Outcome(ProcessStreamOutcome::Completed) => {
                return match screen_resize::classify(normal_exit, viewport, &stdout) {
                    screen_resize::Outcome::Acknowledged => Ok(viewport),
                    screen_resize::Outcome::InvalidAcknowledgment
                    | screen_resize::Outcome::HelperFailed
                    | screen_resize::Outcome::GroupStopped => {
                        Err(backend.failure(AdapterError::Unavailable))
                    }
                    screen_resize::Outcome::Unconfirmed => {
                        Err(Error::ScreenViewportResizeUnconfirmed)
                    }
                };
            }
            ProcessStreamEvent::Outcome(_) => break,
            _ => {}
        }
    }
    Err(Error::ScreenViewportResizeUnconfirmed)
}
