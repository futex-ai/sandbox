//! Template screen operations over the Boat trusted runtime.

use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use futures_util::StreamExt;
use sandbox_interface::{
    BackendEnsureScreenStackRequest, BackendResizeScreenStackRequest, BackendRunProcessRequest,
    BackendStreamProcessRequest, Error, ProcessEventStream, ProcessStreamEvent,
    ProcessStreamOutcome, ProviderRef, Result, SCREEN_VIEWPORT_MAX_HEIGHT,
    SCREEN_VIEWPORT_MAX_PIXELS, SCREEN_VIEWPORT_MAX_WIDTH, SCREEN_VIEWPORT_MIN_HEIGHT,
    SCREEN_VIEWPORT_MIN_WIDTH, SandboxProcessOutput, SandboxScreens, ScreenStackCapabilities,
    ScreenStackOutcome, ScreenViewportSize,
};
use serde::Deserialize;
use tokio::time::Instant;

use super::configured::BoatSandboxBackend;

const STDOUT_LIMIT: usize = 4096;
const STDERR_LIMIT: usize = 64 * 1024;
const ENSURE_TIMEOUT: Duration = Duration::from_secs(300);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
const TERMINATION_ALLOWANCE: Duration = Duration::from_secs(3);
const RESIZE_SUPERVISOR: &str = include_str!("../runtime/screen_resize_supervisor.py");

/// The helper ended with an error or a signal before its cutoff.
const HELPER_FAILED: i32 = 3;

/// The supervisor stopped the helper group and reaped the helper.
const GROUP_STOPPED: i32 = 124;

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

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum ResizeAcknowledgment {
    Object {
        version: u32,
        width: u32,
        height: u32,
    },
}

#[async_trait]
impl SandboxScreens for BoatSandboxBackend {
    async fn ensure_screen_stack(
        &self,
        request: BackendEnsureScreenStackRequest,
    ) -> Result<ScreenStackOutcome> {
        let sandbox = request.sandbox_provider_ref;
        let output = run_helper(self, sandbox.clone(), "ensure", ENSURE_TIMEOUT).await?;
        if !succeeded(&output) {
            return Err(unavailable(self));
        }
        let capabilities = detect_capabilities(self, sandbox).await;
        Ok(ScreenStackOutcome::Ready { capabilities })
    }

    async fn resize_screen_stack(
        &self,
        request: BackendResizeScreenStackRequest,
    ) -> Result<ScreenViewportSize> {
        resize(self, request).await
    }
}

async fn detect_capabilities(
    backend: &BoatSandboxBackend,
    sandbox: ProviderRef,
) -> ScreenStackCapabilities {
    let Ok(output) = run_helper(backend, sandbox, "capabilities", COMMAND_TIMEOUT).await else {
        return ScreenStackCapabilities::default();
    };
    if !succeeded(&output) {
        return ScreenStackCapabilities::default();
    }
    ScreenStackCapabilities {
        dynamic_resize: matches!(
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

async fn run_helper(
    backend: &BoatSandboxBackend,
    sandbox_provider_ref: ProviderRef,
    action: &str,
    deadline: Duration,
) -> Result<SandboxProcessOutput> {
    backend
        .runtime
        .run_process(BackendRunProcessRequest {
            sandbox_provider_ref,
            command: helper_path(backend).to_owned(),
            args: vec![action.to_owned()],
            cwd: None,
            envs: Default::default(),
            stdout_limit: STDOUT_LIMIT,
            stderr_limit: STDERR_LIMIT,
            deadline,
        })
        .await
}

fn succeeded(output: &SandboxProcessOutput) -> bool {
    output.exited
        && output.exit_code == Some(0)
        && !output.stdout_overflowed
        && !output.stderr_overflowed
}

/// Prepares the resize within the budget before polling the lazy launch stream.
async fn resize(
    backend: &BoatSandboxBackend,
    request: BackendResizeScreenStackRequest,
) -> Result<ScreenViewportSize> {
    let deadline = match request.deadline_at.map(SystemTime::from) {
        Some(deadline) => match deadline.duration_since(SystemTime::now()) {
            Ok(remaining) => remaining.min(COMMAND_TIMEOUT + TERMINATION_ALLOWANCE),
            Err(_) => return Err(unavailable(backend)),
        },
        None => COMMAND_TIMEOUT,
    };
    let minimum_execution = Duration::from_millis(1);
    let execution = deadline
        .checked_sub(TERMINATION_ALLOWANCE)
        .filter(|budget| *budget >= minimum_execution)
        .ok_or_else(|| unavailable(backend))?;
    let dispatch_deadline = Instant::now() + execution;
    let viewport = request.viewport;
    let events = backend
        .runtime
        .stream_process(BackendStreamProcessRequest {
            sandbox_provider_ref: request.sandbox_provider_ref,
            command: "/usr/bin/python3".to_owned(),
            args: vec![
                "-I".to_owned(),
                "-S".to_owned(),
                "-c".to_owned(),
                RESIZE_SUPERVISOR.to_owned(),
                execution.as_millis().to_string(),
                helper_path(backend).to_owned(),
                "resize".to_owned(),
                viewport.width().to_string(),
                viewport.height().to_string(),
            ],
            cwd: None,
            envs: Default::default(),
            stdout_limit: STDOUT_LIMIT,
            stderr_limit: STDERR_LIMIT,
            deadline,
            idle_timeout: deadline,
        })
        .await?;

    if dispatch_deadline.saturating_duration_since(Instant::now()) < minimum_execution {
        return Err(unavailable(backend));
    }
    resize_result(backend, viewport, events).await
}

/// A launcher exit needs the trusted completion frame and provider EOF.
async fn resize_result(
    backend: &BoatSandboxBackend,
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
                return match normal_exit {
                    Some(0) => acknowledge_resize(backend, viewport, &stdout),
                    Some(HELPER_FAILED | GROUP_STOPPED) => Err(unavailable(backend)),
                    _ => Err(Error::ScreenViewportResizeUnconfirmed),
                };
            }
            ProcessStreamEvent::Outcome(_) => break,
            _ => {}
        }
    }
    Err(Error::ScreenViewportResizeUnconfirmed)
}

fn acknowledge_resize(
    backend: &BoatSandboxBackend,
    viewport: ScreenViewportSize,
    stdout: &[u8],
) -> Result<ScreenViewportSize> {
    match serde_json::from_slice::<ResizeAcknowledgment>(stdout) {
        Ok(ResizeAcknowledgment::Object {
            version: 1,
            width,
            height,
        }) if width == viewport.width() && height == viewport.height() => Ok(viewport),
        _ => Err(unavailable(backend)),
    }
}

fn helper_path(backend: &BoatSandboxBackend) -> &str {
    backend.config.runtime_conventions().screen_helper_path()
}

fn unavailable(backend: &BoatSandboxBackend) -> Error {
    Error::BackendUnavailable {
        backend_id: backend.config.backend_id().to_owned(),
    }
}
