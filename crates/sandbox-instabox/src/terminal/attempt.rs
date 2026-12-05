//! Gated preparation and completion deadlines for terminal helpers.

use std::{future::Future, time::Duration};

use sandbox_interface::{BackendTerminal, Error, ProviderRef, ResourceKind, Result};
use sandbox_runtime_assets::trusted_runtime::{
    layout::RuntimeLayout, manifest::Manifest, terminal_record::TerminalRecord,
};
use tokio::time::{Instant, timeout_at};

use crate::{
    InstaboxSandboxBackend,
    backend::access_gate::{AccessPolicy, RuntimeAccess},
    error,
    runtime::exec::ExecResult,
    trusted_runtime::{
        attempt::{Attempt, LaunchResult},
        budget::{StepError, StepResult, preparation_error},
        layout,
    },
};

use super::identity;

/// Create uses 12 s for the first identity read (6 s bootstrap exec + 3 s helper + 3 s cleanup),
/// 9 s for launch (6 + 3), and 9 s for the final identity execs (6 + 3) before the cutoff.
/// That is 30 s + 6 s cleanup reserve + 9 s margin = 45 s.
/// The first lookup in create and recovery can use the operation deadline to absorb a slow
/// bootstrap exec or provider wake.
/// Input uses 12 s for identity + 6 s bootstrap exec + 3 s delivery + 6 s cleanup = 27 s,
/// plus any native upload. Close uses 6 s bootstrap exec + 3 s helper + 6 s cleanup = 15 s.
pub(super) const COMMAND_BUDGET: Duration = Duration::from_secs(45);
/// Allow one cleanup exec under the 5 s `CLEANUP_TIMEOUT`, reply included, plus 1 s margin.
pub(super) const TERMINATION_RESERVE: Duration = Duration::from_secs(6);

pub(super) struct TerminalAccess<'a> {
    backend: &'a InstaboxSandboxBackend,
    access: RuntimeAccess,
    pub(super) prefix: &'a str,
}

impl<'a> TerminalAccess<'a> {
    pub(super) async fn open(
        backend: &'a InstaboxSandboxBackend,
        sandbox: &ProviderRef,
        prefix: &'a str,
        completion: Instant,
    ) -> Result<Self> {
        let cutoff = execution_cutoff(completion).ok_or_else(|| backend.runtime_unavailable())?;
        let Some(access) = backend
            .open_runtime(sandbox, cutoff, AccessPolicy::WakeOnUse)
            .await?
        else {
            return Err(backend.runtime_unavailable());
        };
        Ok(Self {
            backend,
            access,
            prefix,
        })
    }

    pub(super) fn cutoff(&self, completion: Instant) -> Result<Instant> {
        execution_cutoff(completion).ok_or_else(|| self.unavailable())
    }

    pub(super) fn layout(&self) -> Result<RuntimeLayout<'_>> {
        match layout::layout(&self.access.controller) {
            Ok(layout) => Ok(layout),
            Err(source) => Err(Error::internal_with(source, "InstaBox terminal layout")),
        }
    }

    pub(super) fn terminal(&self, record: TerminalRecord) -> Result<BackendTerminal> {
        Ok(BackendTerminal {
            provider_ref: identity::encode(&record.identity),
            provider_log_path: record.identity.log_path(&self.layout()?),
            state: record.state,
        })
    }

    pub(super) async fn prepare(&self, manifest: Manifest, cutoff: Instant) -> Result<Attempt> {
        let Some(transport) = self.backend.runtime.clone() else {
            return Err(self.unavailable());
        };
        match Attempt::prepare(
            transport,
            self.access.machine.clone(),
            self.access.controller.clone(),
            manifest,
            cutoff,
        )
        .await
        {
            Ok(attempt) => Ok(attempt),
            Err(StepError::Failed(error::Error::ExecRefused(cause))) => {
                Err(refused(*cause, self.unavailable()))
            }
            Err(error) => Err(preparation_error(self.backend, error)),
        }
    }

    pub(super) async fn helper(
        &self,
        action: &'static str,
        manifest: Manifest,
        completion: Instant,
    ) -> Result<ExecResult> {
        let cutoff = self.cutoff(completion)?;
        let attempt = self.prepare(manifest, cutoff).await?;
        let mut staging = attempt.abandon_on_drop();
        let result = self.run_helper(cutoff, attempt.run(action)).await;
        staging.clean(completion).await;
        result
    }

    /// Runs a helper within its cutoff and maps confirmed exec refusals.
    pub(super) async fn run_helper(
        &self,
        cutoff: Instant,
        operation: impl Future<Output = StepResult<ExecResult>>,
    ) -> Result<ExecResult> {
        match bounded(cutoff, operation).await {
            Ok(output) => Ok(output),
            Err(error) => Err(step_error(error, self.unavailable())),
        }
    }

    pub(super) async fn launch(
        &self,
        manifest: Manifest,
        tag: &str,
        completion: Instant,
    ) -> Result<()> {
        let cutoff = self.cutoff(completion)?;
        let attempt = self.prepare(manifest, cutoff).await?;
        let mut staging = attempt.abandon_on_drop();
        let request = match attempt.prepare_terminal_launch(tag) {
            Ok(request) => request,
            Err(error) => {
                staging.clean(completion).await;
                return Err(step_error(error, self.unavailable()));
            }
        };
        // An uncertain launch can still use the bundle and publish its record.
        staging.disarm();
        match bounded(cutoff, attempt.run_terminal_launch(request)).await {
            Ok(LaunchResult::Forked) => Ok(()),
            Ok(LaunchResult::NotStarted) => {
                attempt.abandon_on_drop().clean(completion).await;
                Err(self.unavailable())
            }
            Err(StepError::Failed(error::Error::ExecRefused(cause))) => {
                attempt.abandon_on_drop().clean(completion).await;
                Err(refused(*cause, self.unavailable()))
            }
            Err(_) => Err(self.unavailable()),
        }
    }

    pub(super) fn unavailable(&self) -> Error {
        self.backend.runtime_unavailable()
    }
}

pub(super) fn execution_cutoff(completion: Instant) -> Option<Instant> {
    completion
        .checked_sub(TERMINATION_RESERVE)
        .filter(|cutoff| *cutoff > Instant::now())
}

pub(super) async fn bounded<T>(
    cutoff: Instant,
    operation: impl Future<Output = StepResult<T>>,
) -> StepResult<T> {
    match timeout_at(cutoff, operation).await {
        Ok(result) => result,
        Err(_) => Err(StepError::Expired),
    }
}

pub(super) fn step_error(error: StepError, unavailable: Error) -> Error {
    match error {
        StepError::Failed(error::Error::ExecRefused(cause)) => refused(*cause, unavailable),
        _ => unavailable,
    }
}

pub(super) fn refused(cause: error::Error, unavailable: Error) -> Error {
    match cause {
        error::Error::NotFound => Error::NotFound {
            resource: ResourceKind::Sandbox,
        },
        error::Error::InvalidRequest => Error::internal_with(cause, "InstaBox terminal exec"),
        _ => unavailable,
    }
}
