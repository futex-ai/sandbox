//! Process capability backed by the same trusted attempt for all execution modes.

use async_trait::async_trait;
use sandbox_interface::{
    BackendReadOnlyExecRequest, BackendRunProcessRequest, BackendStreamProcessRequest,
    ProcessEventStream, ReadOnlyExecOutput, Result, SandboxProcessOutput, SandboxProcesses,
};

use crate::process::{
    collected,
    execution::{self, OutputAccounting, StreamOptions},
};

use super::{access_gate::AccessPolicy, configured::InstaboxSandboxBackend};

#[async_trait]
impl SandboxProcesses for InstaboxSandboxBackend {
    async fn run_process(&self, request: BackendRunProcessRequest) -> Result<SandboxProcessOutput> {
        collected::run(self, request).await
    }

    async fn stream_process(
        &self,
        request: BackendStreamProcessRequest,
    ) -> Result<ProcessEventStream> {
        execution::stream(
            self,
            request,
            StreamOptions {
                access: AccessPolicy::WakeOnUse,
                output: OutputAccounting::Independent,
            },
        )
        .await
    }

    async fn read_only_exec(
        &self,
        request: BackendReadOnlyExecRequest,
    ) -> Result<ReadOnlyExecOutput> {
        collected::read_only(self, request).await
    }
}
