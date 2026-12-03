//! Cleanup ownership before a workload release can be dispatched.

use crate::{
    error::Error,
    runtime::exec::ExecResult,
    trusted_runtime::{
        attempt::Attempt,
        budget::{StepError, StepResult},
    },
};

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

    pub(super) fn take(&mut self) -> Self {
        Self {
            attempt: self.attempt.take(),
            opening: self.opening,
        }
    }

    /// Transfers ownership on the first dispatch-capable poll of release.
    pub(super) async fn release(&mut self) -> StepResult<ExecResult> {
        let Some(attempt) = self.attempt.clone() else {
            return Err(StepError::Failed(Error::InvalidRequest));
        };
        let request = attempt.prepare_action("release")?;
        self.attempt = None;
        attempt.run_prepared(request).await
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
