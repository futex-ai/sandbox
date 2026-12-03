//! Private exec attempts, including cleanup after ambiguous bootstrap delivery.

use std::{sync::Arc, time::Duration};

use sandbox_runtime_assets::trusted_runtime::{
    attach, command,
    layout::{DEFAULT_WORKLOAD_USER, RuntimeLayout},
    manifest::{Bundle, Manifest},
    staged::digest,
};
use tokio::time::{Instant, timeout, timeout_at};
use uuid::Uuid;

use crate::{
    InstaboxSandboxBackend,
    error::{Error, Result},
    runtime::exec::ExecResult,
    transport::{
        runtime::{
            ExecCommand, InstaboxByteStream, InstaboxRuntimeTransport, MAX_EXEC_TIMEOUT,
            RuntimeRequest,
        },
        runtime_files::{ChunkDownload, StagedUpload},
        runtime_route::{RuntimeRoute, StagedFile},
    },
};

use super::{
    bootstrap,
    budget::{Budget, StepError, StepResult},
    layout,
};

const CLEANUP_TIMEOUT: Duration = Duration::from_secs(2);
const HELPER_TIMEOUT: Duration = Duration::from_secs(300);
const HELPER_REPLY_LIMIT: usize = 64 * 1024;

/// Immutable request identity and budgets for one trusted attempt.
#[derive(Clone)]
pub(crate) struct Attempt {
    transport: Arc<dyn InstaboxRuntimeTransport>,
    machine: String,
    controller: String,
    pub(crate) id: String,
    digest: String,
    budget: Budget,
}

impl Attempt {
    /// Classifies a delivery result against the attempt deadline.
    pub(crate) fn classify<T>(&self, result: Result<T>) -> StepResult<T> {
        self.budget.classify(result)
    }

    /// Prepares the private attempt and checks the workload boundary before dispatch.
    pub(crate) async fn prepare(
        transport: Arc<dyn InstaboxRuntimeTransport>,
        machine: String,
        controller: String,
        manifest: Manifest,
        deadline: Instant,
    ) -> StepResult<Self> {
        let budget = Budget(deadline);
        let layout = budget.classify(checked_layout(&controller))?;
        let id = Uuid::new_v4().simple().to_string();
        let bundle = Bundle::new(
            &layout,
            id.clone(),
            DEFAULT_WORKLOAD_USER.to_owned(),
            manifest,
        );
        let Ok(bytes) = serde_json::to_vec(&bundle) else {
            return Err(StepError::Failed(Error::InvalidRequest));
        };
        let inline = bytes.len() <= bootstrap::INLINE_BUNDLE_LIMIT;
        let bootstrap = budget.classify(bootstrap::command(
            &layout,
            &id,
            inline.then_some(bytes.as_slice()),
        ))?;
        let attempt = Self {
            transport,
            machine,
            controller,
            id,
            digest: digest(&bytes),
            budget,
        };
        let remaining = budget.remaining()?.min(HELPER_TIMEOUT);
        let mut guard = BootstrapGuard(Some(attempt.clone()));
        let prepared = async {
            let output = budget.classify(attempt.exec(bootstrap, remaining).await)?;
            if !output.succeeded() {
                return Err(
                    if output.quiet_exit() && (60..=70).contains(&output.exit_code) {
                        StepError::Refused(output.exit_code)
                    } else {
                        StepError::Failed(Error::InvalidResponse)
                    },
                );
            }
            if !inline {
                let target = StagedFile::bundle(&attempt.machine, &attempt.id);
                attempt.upload(target, bytes).await?;
            }
            Ok(())
        };
        let result = match timeout_at(deadline, prepared).await {
            Ok(result) => result,
            Err(_) => Err(StepError::Expired),
        };
        if result.is_err() {
            attempt.abandon().await;
        }
        guard.0 = None;
        result?;
        Ok(attempt)
    }

    /// Launches the supervisor and waits for detached readiness.
    pub(crate) async fn supervise(&self) -> StepResult<ExecResult> {
        let request = self.prepare_helper(
            |layout| command::detached_supervise(layout, &self.id, &self.digest),
            None,
        )?;
        self.run_prepared(request).await
    }

    /// Reads a detached supervisor's event log from an exact offset.
    pub(crate) async fn attach(&self, offset: u64) -> StepResult<InstaboxByteStream> {
        let remaining = self.budget.remaining()?.min(MAX_EXEC_TIMEOUT);
        let layout = self.budget.classify(checked_layout(&self.controller))?;
        let window = remaining
            .min(attach::MAX_BUDGET)
            .max(Duration::from_millis(1));
        let Ok(command) = attach::command(&layout, &self.id, &self.digest, offset, window) else {
            return Err(StepError::Failed(Error::InvalidRequest));
        };
        let command = self.budget.classify(ExecCommand::new(command, None))?;
        let result = self
            .transport
            .stream(self.request(command, remaining))
            .await;
        self.budget.classify(result)
    }

    /// Executes one trusted loader control action within the absolute budget.
    pub(crate) async fn run(&self, action: &str) -> StepResult<ExecResult> {
        self.run_prepared(self.prepare_action(action)?).await
    }

    /// Builds a bounded control request before transfer of cleanup ownership.
    pub(crate) fn prepare_action(&self, action: &str) -> StepResult<RuntimeRequest> {
        self.prepare_helper(
            |layout| command::loader(layout, &self.id, &self.digest, action, None),
            None,
        )
    }

    /// Sends base64 on stdin to the single trusted file assembly command.
    pub(crate) async fn assemble_inline(&self, stdin: String) -> StepResult<ExecResult> {
        let request = self.prepare_helper(
            |layout| command::assemble_inline(layout, &self.id, &self.digest),
            Some(stdin),
        )?;
        self.run_prepared(request).await
    }

    /// Sends one bounded chunk to native staging.
    pub(crate) async fn upload_chunk(&self, index: usize, bytes: Vec<u8>) -> StepResult<()> {
        let target = StagedFile::chunk(&self.machine, &self.id, index);
        self.upload(target, bytes).await
    }

    async fn upload(&self, target: Result<StagedFile>, bytes: Vec<u8>) -> StepResult<()> {
        let target = self.classify(target)?;
        let timeout = self.budget.remaining()?;
        let result = self
            .transport
            .upload(StagedUpload {
                target,
                bytes,
                timeout,
            })
            .await;
        self.classify(result)
    }

    /// Reads exactly the declared bytes for one trusted export chunk.
    pub(crate) async fn download_chunk(
        &self,
        index: usize,
        expected_bytes: usize,
    ) -> StepResult<Vec<u8>> {
        let target = self.classify(StagedFile::chunk(&self.machine, &self.id, index))?;
        let timeout = self.budget.remaining()?;
        let result = self
            .transport
            .download(ChunkDownload {
                target,
                expected_bytes,
                timeout,
            })
            .await;
        self.classify(result)
    }

    /// Dispatches a prepared helper and checks the absolute deadline on return.
    pub(crate) async fn run_prepared(&self, request: RuntimeRequest) -> StepResult<ExecResult> {
        let result = self.exec_request(request).await;
        self.budget.classify(result)
    }

    /// Attempts a trusted cleanup action within its own small budget.
    pub(crate) async fn cleanup(&self, action: &str) -> Result<ExecResult> {
        let layout = checked_layout(&self.controller)?;
        let command = command::loader(&layout, &self.id, &self.digest, action, None);
        self.bounded_cleanup(command).await
    }

    fn prepare_helper(
        &self,
        build: impl FnOnce(&RuntimeLayout<'_>) -> String,
        stdin: Option<String>,
    ) -> StepResult<RuntimeRequest> {
        let layout = self.budget.classify(checked_layout(&self.controller))?;
        let command = self
            .budget
            .classify(ExecCommand::new(build(&layout), stdin))?;
        let remaining = self.budget.remaining()?.min(HELPER_TIMEOUT);
        Ok(self.request(command, remaining))
    }

    async fn abandon(&self) {
        if let Ok(layout) = checked_layout(&self.controller) {
            let command = command::abandon(&layout, &self.id);
            let _ = self.bounded_cleanup(command).await;
        }
    }

    async fn bounded_cleanup(&self, command: String) -> Result<ExecResult> {
        let command = ExecCommand::new(command, None)?;
        match timeout(CLEANUP_TIMEOUT, self.exec(command, CLEANUP_TIMEOUT)).await {
            Ok(result) => result,
            Err(_) => Err(Error::DeliveryAmbiguous),
        }
    }

    async fn exec(&self, command: ExecCommand, timeout: Duration) -> Result<ExecResult> {
        self.exec_request(self.request(command, timeout)).await
    }

    async fn exec_request(&self, request: RuntimeRequest) -> Result<ExecResult> {
        let bytes = self.transport.exec(request, HELPER_REPLY_LIMIT).await?;
        ExecResult::decode(&bytes)
    }

    fn request(&self, command: ExecCommand, timeout: Duration) -> RuntimeRequest {
        RuntimeRequest {
            route: RuntimeRoute::Exec(self.machine.clone()),
            command,
            timeout,
        }
    }
}

/// Maps preparation failures for file and process calls.
#[track_caller]
pub(crate) fn preparation_error(
    backend: &InstaboxSandboxBackend,
    error: StepError,
) -> sandbox_interface::Error {
    match error {
        StepError::Refused(_) | StepError::Failed(Error::InvalidRequest) => {
            sandbox_interface::Error::internal_with(error, "InstaBox runtime preparation")
        }
        StepError::Expired | StepError::Failed(_) => backend.runtime_unavailable(),
    }
}

fn checked_layout(controller: &str) -> Result<RuntimeLayout<'_>> {
    match layout::layout(controller) {
        Ok(layout) => Ok(layout),
        Err(_) => Err(Error::InvalidRequest),
    }
}

struct BootstrapGuard(Option<Attempt>);

impl Drop for BootstrapGuard {
    fn drop(&mut self) {
        if let Some(attempt) = self.0.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let _cleanup = runtime.spawn(async move { attempt.abandon().await });
        }
    }
}
