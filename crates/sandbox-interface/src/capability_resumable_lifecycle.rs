//! Optional pause and resume operations for resumable sandboxes.

use async_trait::async_trait;

use crate::{BackendSandbox, ProviderRef, Result};

/// Optional pause and resume operations for resumable sandboxes.
///
/// Adapters never pause, resume, or wake a one-shot sandbox.
#[unimock::unimock(api = SandboxResumableLifecycleMock)]
#[async_trait]
pub trait SandboxResumableLifecycle: Send + Sync {
    /// Resumes or reconnects one provider sandbox.
    ///
    /// For a one-shot sandbox, this operation may only verify that it is
    /// already running. The original provider deadline stays in effect.
    async fn resume_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox>;
    /// Pauses a resumable sandbox when the provider supports the operation.
    /// A one-shot sandbox rejects this operation.
    async fn pause_sandbox(&self, provider_ref: ProviderRef) -> Result<BackendSandbox>;
}
