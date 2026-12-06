//! Gated access to the digest-verified terminal attempts.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use sandbox_interface::{Error, ProviderRef, ResourceKind, Result, TERMINAL_INPUT_MAX_BYTES};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes, manifest::Manifest, staged::CHUNK_BYTES,
};
use tokio::time::{Instant, timeout_at};

use crate::{
    backend::access_gate::ReservePolicy,
    error::Error as AdapterError,
    runtime::api::{BoatRuntimeApi, HelperOutput},
    trusted_runtime::{
        attempt::{AbandonAttempt, Attempt},
        budget::{StepError, StepResult},
    },
};

use super::BoatTrustedRuntime;

mod transcript;

const _: () = assert!(TERMINAL_INPUT_MAX_BYTES <= CHUNK_BYTES);

/// Time reserved for the provider to terminate a helper and remove staging.
pub(crate) const TERMINATION_RESERVE: Duration = Duration::from_secs(3);

const DETACHED_COMMAND_TIMEOUT: Duration = Duration::from_secs(600);

/// Private runtime access for one public terminal operation.
#[async_trait]
pub(crate) trait BoatTerminalRuntime: Send + Sync {
    /// Opens a running sandbox once and accounts for access in the deadline.
    async fn terminal_access(
        &self,
        sandbox: &ProviderRef,
        deadline: Instant,
        reservation: ReservePolicy,
    ) -> Result<TerminalAccess>;
}

#[async_trait]
impl BoatTerminalRuntime for BoatTrustedRuntime {
    async fn terminal_access(
        &self,
        sandbox: &ProviderRef,
        deadline: Instant,
        reservation: ReservePolicy,
    ) -> Result<TerminalAccess> {
        if self.access(sandbox, deadline, reservation).await?.is_none() {
            return Err(self.unavailable());
        }
        Ok(TerminalAccess {
            api: self.api.clone(),
            sandbox: sandbox.as_str().to_owned(),
            workload: self.config.workload_user().to_owned(),
            backend_id: self.config.backend_id().to_owned(),
        })
    }
}

/// An attempt factory for a sandbox that passed the access gate.
pub(crate) struct TerminalAccess {
    api: Arc<dyn BoatRuntimeApi>,
    sandbox: String,
    workload: String,
    backend_id: String,
}

impl TerminalAccess {
    /// Builds and runs one collected terminal action under a completion deadline.
    pub(crate) async fn helper(
        &self,
        action: &'static str,
        manifest: Manifest,
        completion: Instant,
    ) -> Result<HelperOutput> {
        let cutoff = self.execution_cutoff(completion)?;
        let attempt = self.prepare(manifest, cutoff).await?;
        let mut staging = attempt.abandon_on_drop();
        let result = timeout_at(cutoff, attempt.run(action)).await;
        self.clean(&attempt, &mut staging, completion).await;
        self.step_output(result)
    }

    /// Gives a detached launcher the provider's maximum command lifetime.
    /// The absolute cutoff only bounds the start acknowledgment.
    pub(crate) async fn launch(
        &self,
        manifest: Manifest,
        tag: &str,
        completion: Instant,
    ) -> Result<()> {
        let cutoff = self.execution_cutoff(completion)?;
        let attempt = self.prepare(manifest, cutoff).await?;
        let mut staging = attempt.abandon_on_drop();
        let command = match attempt.terminal_command(tag) {
            Ok(command) => command,
            Err(_) => return Err(Error::internal_message("invalid Boat terminal launch tag")),
        };
        if Instant::now() >= cutoff {
            return Err(self.unavailable());
        }
        // An uncertain launch may still publish a record using this bundle.
        staging.disarm();
        match timeout_at(
            cutoff,
            self.api
                .start(&self.sandbox, command, DETACHED_COMMAND_TIMEOUT),
        )
        .await
        {
            Ok(Ok(_)) if Instant::now() < cutoff => Ok(()),
            Ok(Err(
                error @ (AdapterError::InvalidRequest
                | AdapterError::NotFound
                | AdapterError::Unauthorized),
            )) => {
                let mut staging = attempt.abandon_on_drop();
                self.clean(&attempt, &mut staging, completion).await;
                Err(self.step_error(StepError::Failed(error)))
            }
            _ => Err(self.unavailable()),
        }
    }

    /// Stages bytes once and checks the exact normal input acknowledgment.
    pub(crate) async fn input(
        &self,
        manifest: Manifest,
        bytes: Vec<u8>,
        completion: Instant,
    ) -> Result<()> {
        let cutoff = self.execution_cutoff(completion)?;
        let attempt = self.prepare(manifest, cutoff).await?;
        let mut staging = attempt.abandon_on_drop();
        let upload = async {
            let remaining = attempt.remaining()?;
            attempt
                .api
                .upload(
                    &attempt.sandbox,
                    attempt.path("terminal-input"),
                    bytes,
                    remaining,
                )
                .await
        };
        if !matches!(timeout_at(cutoff, upload).await, Ok(Ok(()))) || Instant::now() >= cutoff {
            self.clean(&attempt, &mut staging, completion).await;
            return Err(self.unavailable());
        }
        let input = timeout_at(cutoff, attempt.run("terminal-input")).await;
        self.clean(&attempt, &mut staging, completion).await;
        match input {
            Ok(Ok(output)) if output.normal => match (output.exit_code, output.stdout.as_str()) {
                (Some(0), exit_codes::TERMINAL_INPUT_ACK) => Ok(()),
                (Some(exit_codes::NOT_FOUND), "") => Err(Error::NotFound {
                    resource: ResourceKind::Terminal,
                }),
                (Some(exit_codes::NOT_REGULAR | exit_codes::FAILED), "") => {
                    Err(Error::internal_message("Boat terminal input was refused"))
                }
                (
                    Some(exit_codes::STAGED_PAYLOAD_INVALID | exit_codes::TERMINAL_INPUT_EXPIRED),
                    "",
                ) => Err(self.unavailable()),
                _ => Err(Error::DeliveryUnknown),
            },
            _ => Err(Error::DeliveryUnknown),
        }
    }

    /// Reports budget expiry or an unavailable transport without request data.
    pub(crate) fn unavailable(&self) -> Error {
        Error::BackendUnavailable {
            backend_id: self.backend_id.clone(),
        }
    }

    fn execution_cutoff(&self, completion: Instant) -> Result<Instant> {
        completion
            .checked_sub(TERMINATION_RESERVE)
            .filter(|cutoff| *cutoff > Instant::now())
            .ok_or_else(|| self.unavailable())
    }

    async fn prepare(&self, manifest: Manifest, cutoff: Instant) -> Result<Attempt> {
        let prepare = Attempt::prepare(
            self.api.clone(),
            self.sandbox.clone(),
            self.workload.clone(),
            manifest,
            cutoff,
        );
        match timeout_at(cutoff, prepare).await {
            Ok(Ok(attempt)) => Ok(attempt),
            Ok(Err(error)) => Err(self.step_error(error)),
            Err(_) => Err(self.unavailable()),
        }
    }

    async fn clean(&self, attempt: &Attempt, staging: &mut AbandonAttempt, completion: Instant) {
        let result = timeout_at(completion, attempt.cleanup("clean")).await;
        if result.as_ref().is_ok_and(|output| {
            output
                .as_ref()
                .is_ok_and(BoatTrustedRuntime::helper_succeeded)
        }) {
            staging.disarm();
        }
    }

    fn step_output(
        &self,
        result: std::result::Result<StepResult<HelperOutput>, tokio::time::error::Elapsed>,
    ) -> Result<HelperOutput> {
        match result {
            Ok(Ok(output)) => Ok(output),
            Ok(Err(error)) => Err(self.step_error(error)),
            Err(_) => Err(self.unavailable()),
        }
    }

    fn step_error(&self, error: StepError) -> Error {
        match error {
            StepError::Failed(AdapterError::NotFound) => Error::NotFound {
                resource: ResourceKind::Sandbox,
            },
            _ => self.unavailable(),
        }
    }
}
