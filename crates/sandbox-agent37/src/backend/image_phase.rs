//! Isolated workload shells with bounded capture and metadata-only failure results.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_interface::{
    BackendStreamProcessRequest, Error, IMAGE_COMMAND_OUTPUT_MAX_BYTES, PROCESS_RUN_MAX_ARGV_BYTES,
    ProcessStreamEvent, ProcessStreamOutcome, ProviderRef, Result, RetainedSandboxRef,
};
use tokio::time::Instant;

use crate::{
    error::Error as AdapterError,
    process::{self, Mode},
    trusted_runtime::image,
};

use super::Agent37SandboxBackend;

const TIMEOUT: Duration = Duration::from_secs(300);

enum Phase {
    Setup,
    Verify(usize),
}

pub(super) struct PhaseRequest {
    phase: Phase,
    request: BackendStreamProcessRequest,
}

pub(super) fn requests(
    source: &ProviderRef,
    setup: String,
    verify: Vec<String>,
) -> Result<Vec<PhaseRequest>> {
    std::iter::once((Phase::Setup, setup))
        .chain(
            verify
                .into_iter()
                .enumerate()
                .map(|(index, script)| (Phase::Verify(index), script)),
        )
        .map(|(phase, script)| PhaseRequest::new(source, script, phase))
        .collect()
}

impl PhaseRequest {
    fn new(source: &ProviderRef, mut script: String, phase: Phase) -> Result<Self> {
        let command = "/usr/bin/python3".to_owned();
        let mut args = ["-I", "-S", "-c", image::CAPTURE_SOURCE]
            .map(str::to_owned)
            .to_vec();
        args.push(IMAGE_COMMAND_OUTPUT_MAX_BYTES.to_string());
        let prefix = "set -eu\n";
        let wrapper_bytes =
            command.len() + args.iter().map(String::len).sum::<usize>() + prefix.len();
        let limit = PROCESS_RUN_MAX_ARGV_BYTES - wrapper_bytes;
        if script.len() > limit {
            return Err(Error::CommandTooLarge { limit });
        }
        script.insert_str(0, prefix);
        args.push(script);
        let request = BackendStreamProcessRequest {
            sandbox_provider_ref: source.clone(),
            command,
            args,
            cwd: None,
            envs: Default::default(),
            stdout_limit: IMAGE_COMMAND_OUTPUT_MAX_BYTES + 1,
            stderr_limit: 16,
            deadline: TIMEOUT,
            idle_timeout: TIMEOUT,
        };
        process::validate(&request, Mode::Stream)?;
        Ok(Self { phase, request })
    }

    pub(super) async fn run(
        self,
        backend: &Agent37SandboxBackend,
        source: &RetainedSandboxRef,
    ) -> Result<()> {
        let Self { phase, request } = self;
        let deadline = Instant::now() + request.deadline;
        let Some(access) = backend.image_access(&source.provider_ref, deadline).await? else {
            return phase.finish(source, 0, None);
        };
        let mut events = backend
            .process_with_access(request, Mode::Stream, access)
            .await?;
        let mut reported_bytes = 0;
        let mut status = Vec::new();
        let mut helper_succeeded = false;
        while let Some(event) = events.next().await {
            match event {
                ProcessStreamEvent::Started { .. } => {}
                ProcessStreamEvent::Stdout(bytes) => {
                    let Some(count) = image::capture_bytes(&bytes) else {
                        break;
                    };
                    reported_bytes += count;
                }
                ProcessStreamEvent::Stderr(bytes) => status.extend(bytes),
                ProcessStreamEvent::Exited { exit_code, exited } => {
                    helper_succeeded = exited && exit_code == 0;
                }
                ProcessStreamEvent::Outcome(ProcessStreamOutcome::Completed)
                    if helper_succeeded =>
                {
                    let Some(code) = image::capture_status(&status) else {
                        break;
                    };
                    return phase.finish(source, reported_bytes, Some(code));
                }
                ProcessStreamEvent::Outcome(
                    ProcessStreamOutcome::DeadlineExpired | ProcessStreamOutcome::IdleTimeout,
                ) => return phase.finish(source, reported_bytes, None),
                _ => break,
            }
        }
        Err(backend.failure(AdapterError::Unavailable))
    }
}

impl Phase {
    fn finish(
        self,
        source: &RetainedSandboxRef,
        reported_bytes: usize,
        code: Option<i16>,
    ) -> Result<()> {
        let Some(command) = image::capture_failure(reported_bytes, code) else {
            return Ok(());
        };
        let command = Some(command);
        let retained_sandbox = Some(source.clone());
        Err(match self {
            Self::Setup => Error::ImageSetupFailed {
                command,
                retained_sandbox,
            },
            Self::Verify(index) => Error::ImageVerificationFailed {
                index,
                command,
                retained_sandbox,
            },
        })
    }
}
