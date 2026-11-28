//! Workload image commands with bounded capture and metadata-only failures.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_interface::{
    BackendStreamProcessRequest, Error, IMAGE_COMMAND_OUTPUT_MAX_BYTES, ImageCommandFailure,
    PROCESS_RUN_MAX_ARGV_BYTES, ProcessStreamEvent, ProcessStreamOutcome, ProviderRef, Result,
};

use crate::process;

use super::{configured::BoatSandboxBackend, mapping};

const IMAGE_COMMAND_TIMEOUT: Duration = Duration::from_secs(300);
const CAPTURE: &str = include_str!("../trusted_runtime/helpers/image_capture.py");

enum ImagePhase {
    Setup,
    Verify(usize),
}

/// A validated workload request with the image phase it serves.
pub(super) struct ImagePhaseRequest {
    request: BackendStreamProcessRequest,
    phase: ImagePhase,
}

/// Builds and validates setup followed by verification in request order.
pub(super) fn validated_requests(
    source_provider_ref: &ProviderRef,
    setup_script: String,
    verify_commands: Vec<String>,
) -> Result<Vec<ImagePhaseRequest>> {
    let mut phases = Vec::with_capacity(verify_commands.len() + 1);
    phases.push(ImagePhaseRequest::new(
        source_provider_ref,
        setup_script,
        ImagePhase::Setup,
    )?);
    for (index, script) in verify_commands.into_iter().enumerate() {
        phases.push(ImagePhaseRequest::new(
            source_provider_ref,
            script,
            ImagePhase::Verify(index),
        )?);
    }
    Ok(phases)
}

impl ImagePhaseRequest {
    fn new(
        source_provider_ref: &ProviderRef,
        mut script: String,
        phase: ImagePhase,
    ) -> Result<Self> {
        let command = "/usr/bin/python3".to_owned();
        let mut args = vec![
            "-I".to_owned(),
            "-S".to_owned(),
            "-c".to_owned(),
            CAPTURE.to_owned(),
            IMAGE_COMMAND_OUTPUT_MAX_BYTES.to_string(),
        ];
        let prefix = "set -eu\n";
        let wrapper_bytes =
            command.len() + args.iter().map(String::len).sum::<usize>() + prefix.len();
        let limit = PROCESS_RUN_MAX_ARGV_BYTES.saturating_sub(wrapper_bytes);
        if script.len() > limit {
            return Err(Error::CommandTooLarge { limit });
        }
        script.insert_str(0, prefix);
        args.push(script);

        let request = BackendStreamProcessRequest {
            sandbox_provider_ref: source_provider_ref.clone(),
            command,
            args,
            cwd: None,
            envs: Default::default(),
            stdout_limit: IMAGE_COMMAND_OUTPUT_MAX_BYTES + 1,
            stderr_limit: 16,
            deadline: IMAGE_COMMAND_TIMEOUT,
            idle_timeout: IMAGE_COMMAND_TIMEOUT,
        };
        process::validate(&request)?;
        Ok(Self { request, phase })
    }
}

/// Runs one non-login shell within the workload supervisor and its access budget.
pub(super) async fn run(backend: &BoatSandboxBackend, phase: ImagePhaseRequest) -> Result<()> {
    let ImagePhaseRequest { request, phase } = phase;
    let mut events = backend.runtime.stream_process(request).await?;

    // The helper reports capture length on stdout and the shell status on stderr.
    let mut reported_bytes = 0;
    let mut status = Vec::new();
    let mut helper_succeeded = false;
    while let Some(event) = events.next().await {
        match event {
            ProcessStreamEvent::Started { .. } => {}
            ProcessStreamEvent::Stdout(bytes) if bytes.iter().all(|&byte| byte == 0) => {
                reported_bytes += bytes.len();
            }
            ProcessStreamEvent::Stderr(bytes) => status.extend(bytes),
            ProcessStreamEvent::Exited { exit_code, exited } => {
                helper_succeeded = exited && exit_code == 0;
            }
            ProcessStreamEvent::Outcome(ProcessStreamOutcome::Completed) if helper_succeeded => {
                let Ok(code) = serde_json::from_slice::<i16>(&status) else {
                    break;
                };
                return phase.finish(reported_bytes, Some(code));
            }
            ProcessStreamEvent::Outcome(
                ProcessStreamOutcome::DeadlineExpired | ProcessStreamOutcome::IdleTimeout,
            ) => return phase.finish(reported_bytes, None),
            _ => break,
        }
    }
    Err(mapping::backend_unavailable(backend.config.backend_id()))
}

impl ImagePhase {
    fn finish(self, reported_bytes: usize, code: Option<i16>) -> Result<()> {
        if code == Some(0) {
            return Ok(());
        }
        let command = Some(ImageCommandFailure {
            exit_code: code.map(|code| i32::from(code).abs()),
            exited: code.is_some_and(|code| code >= 0),
            output_bytes: reported_bytes.min(IMAGE_COMMAND_OUTPUT_MAX_BYTES),
            output_truncated: reported_bytes > IMAGE_COMMAND_OUTPUT_MAX_BYTES,
        });
        Err(match self {
            Self::Setup => Error::ImageSetupFailed {
                command,
                retained_sandbox: None,
            },
            Self::Verify(index) => Error::ImageVerificationFailed {
                index,
                command,
                retained_sandbox: None,
            },
        })
    }
}
