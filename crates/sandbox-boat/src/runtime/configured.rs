//! Trusted runtime composition and capability orchestration.

use std::{fmt, sync::Arc, time::Duration};

use async_trait::async_trait;
use sandbox_interface::{
    BackendFileContent, BackendReadFileRequest, BackendReadOnlyExecRequest,
    BackendRunProcessRequest, BackendStreamProcessRequest, BackendWriteFileRequest,
    ProcessEventStream, ProviderRef, ReadOnlyExecOutput, Result, SandboxProcessOutput,
};
use tokio::time::{Instant, timeout_at};

use crate::{
    backend::access_gate,
    config::BoatAdapterConfig,
    control::{api::BoatControlApi, types::BoatSandbox},
    files,
    process::{self, execution::ProcessMode},
};

use super::api::{BoatRuntimeApi, HelperOutput};

pub(crate) mod terminals;

/// An adapter-generated command for the trusted root helper loader.
pub struct TrustedHelperCommand(String);

impl TrustedHelperCommand {
    /// Wraps the exact command built by the adapter.
    #[must_use]
    pub fn new(command: String) -> Self {
        Self(command)
    }

    /// Returns the command for provider dispatch.
    #[must_use]
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl fmt::Debug for TrustedHelperCommand {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TrustedHelperCommand([redacted])")
    }
}

/// Supported runtime operations over a Boat sandbox.
#[unimock::unimock(api = BoatRuntimeMock)]
#[async_trait]
pub trait BoatRuntime: Send + Sync {
    /// Executes a collected direct-argv process.
    async fn run_process(&self, request: BackendRunProcessRequest) -> Result<SandboxProcessOutput>;
    /// Executes an incremental direct-argv process.
    async fn stream_process(
        &self,
        request: BackendStreamProcessRequest,
    ) -> Result<ProcessEventStream>;
    /// Executes stateless combined-output argv without PTY allocation.
    async fn read_only_exec(
        &self,
        request: BackendReadOnlyExecRequest,
    ) -> Result<ReadOnlyExecOutput>;
    /// Reads through one confined regular-file descriptor.
    async fn read_file(&self, request: BackendReadFileRequest) -> Result<BackendFileContent>;
    /// Performs verified atomic replacement with trusted uncertainty fencing.
    async fn write_file(&self, request: BackendWriteFileRequest) -> Result<()>;
    /// Runs a trusted root helper after the sandbox access gate.
    /// The timeout covers access and execution. The caller verifies the output.
    async fn trusted_helper(
        &self,
        provider_ref: &ProviderRef,
        command: TrustedHelperCommand,
        timeout: Duration,
    ) -> Result<HelperOutput>;
}

/// Trusted runtime implemented over Boat's documented HTTPS API.
pub struct BoatTrustedRuntime {
    pub(crate) config: BoatAdapterConfig,
    pub(crate) api: Arc<dyn BoatRuntimeApi>,
    control: Arc<dyn BoatControlApi>,
}

impl BoatTrustedRuntime {
    /// Composes a runtime without making provider calls.
    #[must_use]
    pub fn new(
        config: BoatAdapterConfig,
        control: Arc<dyn BoatControlApi>,
        api: Arc<dyn BoatRuntimeApi>,
    ) -> Self {
        Self {
            config,
            api,
            control,
        }
    }
    /// Applies the lifecycle gate within the existing runtime call budget.
    pub(crate) async fn access(
        &self,
        provider_ref: &ProviderRef,
        deadline: Instant,
        reservation: access_gate::ReservePolicy,
    ) -> Result<Option<BoatSandbox>> {
        access_gate::open(
            self.control.as_ref(),
            &self.config,
            provider_ref,
            deadline,
            reservation,
        )
        .await
    }
    pub(crate) fn unavailable(&self) -> sandbox_interface::Error {
        sandbox_interface::Error::BackendUnavailable {
            backend_id: self.config.backend_id().to_owned(),
        }
    }
    pub(crate) fn helper_succeeded(output: &HelperOutput) -> bool {
        output.normal && output.exit_code == Some(0) && output.stdout.is_empty()
    }
}

#[async_trait]
impl BoatRuntime for BoatTrustedRuntime {
    async fn run_process(&self, request: BackendRunProcessRequest) -> Result<SandboxProcessOutput> {
        process::collected::run(self, request).await
    }
    async fn stream_process(
        &self,
        request: BackendStreamProcessRequest,
    ) -> Result<ProcessEventStream> {
        process::execution::stream(self, request, ProcessMode::Streaming).await
    }
    async fn read_only_exec(
        &self,
        request: BackendReadOnlyExecRequest,
    ) -> Result<ReadOnlyExecOutput> {
        process::collected::read_only(self, request).await
    }
    async fn read_file(&self, request: BackendReadFileRequest) -> Result<BackendFileContent> {
        files::read::read(self, request).await
    }
    async fn write_file(&self, request: BackendWriteFileRequest) -> Result<()> {
        files::write::write(self, request).await
    }
    async fn trusted_helper(
        &self,
        provider_ref: &ProviderRef,
        command: TrustedHelperCommand,
        timeout: Duration,
    ) -> Result<HelperOutput> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or_else(|| self.unavailable())?;
        if self
            .access(
                provider_ref,
                deadline,
                access_gate::ReservePolicy::HelperDeadline,
            )
            .await?
            .is_none()
        {
            return Err(self.unavailable());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(self.unavailable());
        }
        let helper = self
            .api
            .helper(provider_ref.as_str(), command.into_inner(), remaining);
        match timeout_at(deadline, helper).await {
            Ok(Ok(output)) if Instant::now() < deadline => Ok(output),
            _ => Err(self.unavailable()),
        }
    }
}
