//! One terminal operation's instance access, helper cutoffs, and cleanup.

use std::time::Duration;

use sandbox_interface::{Error, ProviderRef, Result};
use tokio::time::{Instant, timeout_at};

use crate::{
    error::{Error as AdapterError, Result as AdapterResult},
    runtime::Attempt,
    transport::exec::HelperOutput,
    trusted_runtime::manifest::Manifest,
};

use super::{Agent37SandboxBackend, access::Access};

/// Holds time for the attempt abandon and the caller's reply.
const TERMINATION_RESERVE: Duration = Duration::from_secs(3);

/// Instance access and attempt preparation within one terminal call.
pub(super) struct TerminalAccess<'a> {
    backend: &'a Agent37SandboxBackend,
    access: Access,
}

impl Agent37SandboxBackend {
    /// Verifies the instance before dispatching any terminal helper.
    pub(super) async fn terminal_access(
        &self,
        sandbox: &ProviderRef,
        deadline: Instant,
    ) -> Result<TerminalAccess<'_>> {
        let access = self
            .runtime_access(sandbox, deadline, false)
            .await?
            .ok_or_else(|| self.terminal_unavailable())?;
        Ok(TerminalAccess {
            backend: self,
            access,
        })
    }

    /// Reports an unavailable terminal operation without including its data.
    pub(super) fn terminal_unavailable(&self) -> Error {
        self.failure(AdapterError::Unavailable)
    }
}

impl TerminalAccess<'_> {
    /// Completion deadline capped by the original instance lifetime.
    pub(super) fn deadline(&self) -> Instant {
        self.access.deadline
    }

    /// Uses the deployment's validated supervisor tag prefix.
    pub(super) fn tag_prefix(&self) -> &str {
        self.backend
            .config
            .runtime_conventions()
            .terminal_tag_prefix()
    }

    /// Derives a cutoff before dispatch and keeps the full cleanup reserve.
    pub(super) fn cutoff(&self, completion: Instant) -> Result<Instant> {
        completion
            .min(self.deadline())
            .checked_sub(TERMINATION_RESERVE)
            .filter(|cutoff| *cutoff > Instant::now())
            .ok_or_else(|| self.unavailable())
    }

    /// Runs bootstrap and stages the manifest within the same execution cutoff.
    pub(super) async fn prepare(&self, manifest: Manifest, cutoff: Instant) -> Result<Attempt> {
        self.result(
            Attempt::prepare(
                self.backend.exec.clone(),
                self.access.target.clone(),
                self.backend.config.runtime_conventions(),
                self.access.workspace.clone(),
                manifest,
                cutoff,
            )
            .await,
        )
    }

    /// Runs and abandons an attempt for a single collected helper.
    pub(super) async fn helper(&self, manifest: Manifest, action: &str) -> Result<HelperOutput> {
        let cutoff = self.cutoff(self.deadline())?;
        let attempt = self.prepare(manifest, cutoff).await?;
        let output = attempt.terminal_action(action, None, cutoff).await;
        self.abandon(attempt).await;
        self.result(output)
    }

    /// Reserves at most the time left before the terminal operation returns.
    pub(super) async fn abandon(&self, attempt: Attempt) {
        let _ = timeout_at(self.deadline(), attempt.abandon()).await;
    }

    /// Treats attempt or transport failure as an unavailable helper result.
    pub(super) fn result<T>(&self, result: AdapterResult<T>) -> Result<T> {
        match result {
            Ok(value) => Ok(value),
            Err(_) => Err(self.unavailable()),
        }
    }

    /// Reports expiry or unconfirmed transport.
    pub(super) fn unavailable(&self) -> Error {
        self.backend.terminal_unavailable()
    }
}
