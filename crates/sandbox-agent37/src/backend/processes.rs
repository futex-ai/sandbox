//! Shared capability entry points for collected, streaming, and stateless runs.

use std::collections::BTreeMap;

use async_trait::async_trait;
use futures_util::StreamExt;
use sandbox_interface::{
    BackendReadOnlyExecRequest, BackendRunProcessRequest, BackendStreamProcessRequest, Error,
    ProcessEventStream, ProcessStreamEvent, ProcessStreamOutcome, ReadOnlyExecOutput, Result,
    SandboxProcessOutput, SandboxProcesses,
};
use tokio::time::Instant;

use crate::{
    error::Error as AdapterError,
    process::{self, Mode, Settings},
    runtime::Attempt,
};

use super::{Agent37SandboxBackend, access::Access};

#[async_trait]
impl SandboxProcesses for Agent37SandboxBackend {
    async fn run_process(&self, request: BackendRunProcessRequest) -> Result<SandboxProcessOutput> {
        let origin = Instant::now();
        let request = BackendStreamProcessRequest {
            sandbox_provider_ref: request.sandbox_provider_ref,
            command: request.command,
            args: request.args,
            cwd: request.cwd,
            envs: request.envs,
            stdout_limit: request.stdout_limit,
            stderr_limit: request.stderr_limit,
            deadline: request.deadline,
            idle_timeout: request.deadline,
        };
        let mut events = self.process(request, Mode::Collected, origin).await?;
        let mut output = SandboxProcessOutput::default();
        while let Some(event) = events.next().await {
            match event {
                ProcessStreamEvent::Stdout(bytes) => output.stdout.extend(bytes),
                ProcessStreamEvent::Stderr(bytes) => output.stderr.extend(bytes),
                ProcessStreamEvent::Exited { exit_code, exited } => {
                    output.exit_code = Some(exit_code);
                    output.exited = exited;
                }
                ProcessStreamEvent::Outcome(ProcessStreamOutcome::StdoutOverflow) => {
                    output.stdout_overflowed = true
                }
                ProcessStreamEvent::Outcome(ProcessStreamOutcome::StderrOverflow) => {
                    output.stderr_overflowed = true
                }
                ProcessStreamEvent::Outcome(
                    ProcessStreamOutcome::TransportFailure
                    | ProcessStreamOutcome::ConsumerBackpressure,
                ) => {
                    return Err(self.failure(AdapterError::Unavailable));
                }
                _ => {}
            }
        }
        Ok(output)
    }

    async fn stream_process(
        &self,
        request: BackendStreamProcessRequest,
    ) -> Result<ProcessEventStream> {
        self.process(request, Mode::Stream, Instant::now()).await
    }

    async fn read_only_exec(
        &self,
        request: BackendReadOnlyExecRequest,
    ) -> Result<ReadOnlyExecOutput> {
        let origin = Instant::now();
        let request = BackendStreamProcessRequest {
            sandbox_provider_ref: request.sandbox_provider_ref,
            command: request.executable,
            args: request.args,
            cwd: Some(request.cwd),
            envs: BTreeMap::new(),
            stdout_limit: request.output_limit,
            stderr_limit: request.output_limit,
            deadline: request.timeout,
            idle_timeout: request.timeout,
        };
        let mut events = self.process(request, Mode::ReadOnly, origin).await?;
        let mut bytes = Vec::new();
        let mut code = None;
        while let Some(event) = events.next().await {
            match event {
                ProcessStreamEvent::Stdout(part) | ProcessStreamEvent::Stderr(part) => {
                    bytes.extend(part)
                }
                ProcessStreamEvent::Exited {
                    exit_code,
                    exited: true,
                } => code = Some(exit_code),
                ProcessStreamEvent::Outcome(ProcessStreamOutcome::Completed) => {
                    if let Some(exit_code) = code {
                        return Ok(ReadOnlyExecOutput { bytes, exit_code });
                    }
                    break;
                }
                ProcessStreamEvent::Outcome(
                    ProcessStreamOutcome::StdoutOverflow | ProcessStreamOutcome::StderrOverflow,
                ) => {
                    return Err(Error::ReadOnlyOutputTooLarge);
                }
                ProcessStreamEvent::Outcome(_) => {
                    return Err(self.failure(AdapterError::Unavailable));
                }
                _ => {}
            }
        }
        Err(self.failure(AdapterError::Unavailable))
    }
}

impl Agent37SandboxBackend {
    /// Validates and prepares each process with its access and launch policy.
    pub(super) async fn process(
        &self,
        request: BackendStreamProcessRequest,
        mode: Mode<'_>,
        origin: Instant,
    ) -> Result<ProcessEventStream> {
        process::validate(&request, mode)?;
        let deadline = origin
            .checked_add(request.deadline)
            .ok_or_else(|| Error::internal_message("Agent37 process deadline overflow"))?;
        if Instant::now() >= deadline {
            return Ok(process::expired());
        }
        let reference = &request.sandbox_provider_ref;
        let access = match mode {
            Mode::Resize {
                caller_deadline: true,
                ..
            } => self.running_access(reference, deadline).await?,
            _ => {
                self.runtime_access(reference, deadline, matches!(mode, Mode::ReadOnly))
                    .await?
            }
        };
        let Some(access) = access else {
            return Ok(process::expired());
        };
        self.process_with_access(request, mode, access).await
    }

    pub(super) async fn process_with_access(
        &self,
        request: BackendStreamProcessRequest,
        mode: Mode<'_>,
        access: Access,
    ) -> Result<ProcessEventStream> {
        let settings = Settings::new(&request, mode, access.deadline);
        let manifest = process::manifest(request, access.workspace.clone(), access.deadline);
        let attempt = Attempt::prepare_with_release_cutoff(
            self.exec.clone(),
            access.target,
            self.config.runtime_conventions(),
            access.workspace,
            manifest,
            access.deadline,
            settings.release_cutoff(),
        )
        .await;
        match attempt {
            Ok(attempt) => self.result(process::events(attempt, settings)),
            Err(AdapterError::DeadlineExpired) => Ok(process::expired()),
            Err(error) => Err(self.failure(error)),
        }
    }
}
