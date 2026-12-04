//! Cleanup ownership before a workload release can be dispatched.

use sandbox_interface::ProcessStreamOutcome;

use crate::{
    error::Error,
    trusted_runtime::{attempt::Attempt, budget::StepError},
};

use super::stream::{Completion, LaunchResult};

pub(super) struct LaunchLease {
    attempt: Option<Attempt>,
    opening: bool,
}

impl LaunchLease {
    pub(super) fn new(attempt: Attempt) -> Self {
        Self {
            attempt: Some(attempt),
            opening: false,
        }
    }

    pub(super) fn armed(&self) -> bool {
        self.attempt.is_some()
    }

    pub(super) fn opening(&mut self) {
        self.opening = true;
    }

    /// Transfers ownership on the first dispatch-capable poll of release.
    pub(super) fn disarm(&mut self) {
        self.attempt = None;
    }

    pub(super) fn failure(&self, outcome: ProcessStreamOutcome) -> Completion {
        self.failed(outcome, None)
    }

    pub(super) fn step_failure(
        &self,
        error: StepError,
        expired: ProcessStreamOutcome,
    ) -> Completion {
        let outcome = match error {
            StepError::Expired => expired,
            StepError::Failed(_) | StepError::Refused(_) => ProcessStreamOutcome::TransportFailure,
        };
        self.failed(outcome, Some(error))
    }

    /// Only a provider-confirmed refusal proves that a dispatched release did not run.
    pub(super) fn release_failure(
        &self,
        error: StepError,
        expired: ProcessStreamOutcome,
    ) -> Completion {
        if matches!(error, StepError::Failed(Error::ExecRefused(_))) {
            Completion {
                outcome: ProcessStreamOutcome::TransportFailure,
                launch: LaunchResult::ReleaseRefused(error),
            }
        } else {
            self.step_failure(error, expired)
        }
    }

    fn failed(&self, outcome: ProcessStreamOutcome, cause: Option<StepError>) -> Completion {
        let launch = if self.armed() {
            LaunchResult::BeforeRelease(cause)
        } else {
            LaunchResult::MayHaveStarted
        };
        Completion { outcome, launch }
    }

    pub(super) async fn cleanup(&mut self) {
        if let Some(attempt) = self.attempt.take() {
            cleanup_prepared(attempt, self.opening).await;
        }
    }
}

impl Drop for LaunchLease {
    fn drop(&mut self) {
        if let Some(attempt) = self.attempt.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let _cleanup = runtime.spawn(cleanup_prepared(attempt, self.opening));
        }
    }
}

async fn cleanup_prepared(attempt: Attempt, opening: bool) {
    if opening {
        let _ = attempt.cleanup("terminate").await;
    }
    let _ = attempt.cleanup("clean").await;
}
