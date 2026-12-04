//! Phase-aware waits preserve deadline, idle, and bounded PID-discovery outcomes.

use std::{
    future::{Future, poll_fn},
    pin::Pin,
    task::Poll,
    time::Duration,
};

use sandbox_interface::ProcessStreamOutcome;
use tokio::time::Instant;

use crate::{
    runtime::exec::ExecResult,
    trusted_runtime::budget::{StepError, StepResult},
};

use super::reader::Reader;

pub(super) type Release = Pin<Box<dyn Future<Output = StepResult<ExecResult>> + Send>>;

/// A provider step can run concurrently with release or require its reply.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Boundary {
    /// Provider reads can discover a late child after release.
    Provider,
    /// Completion requires a release reply even after all provider output arrived.
    Release,
}

impl Reader {
    pub(super) async fn wait<T>(
        &mut self,
        mut future: Pin<&mut (dyn Future<Output = StepResult<T>> + Send)>,
        boundary: Boundary,
    ) -> std::result::Result<T, ProcessStreamOutcome> {
        loop {
            if self.dropped.is_some() && self.observed.borrow().pid.is_some() {
                return Err(ProcessStreamOutcome::TransportFailure);
            }
            let cutoff = self
                .dropped
                .unwrap_or(self.idle)
                .min(self.settings.deadline);
            let expired = self.expired(cutoff != self.settings.deadline);
            let absolute_expired = self.expired(false);
            tokio::select! {
                biased;
                _ = self.consumer.closed(), if self.dropped.is_none() => {
                    if self.launch.armed() {
                        return Err(ProcessStreamOutcome::TransportFailure);
                    }
                    self.dropped = Some((Instant::now() + Duration::from_secs(3)).min(self.settings.deadline));
                }
                _ = tokio::time::sleep_until(cutoff) => {
                    return Err(expired);
                }
                value = poll_fn(|cx| {
                    if Instant::now() >= cutoff {
                        return Poll::Ready(Err(expired));
                    }
                    if let Some(release) = &mut self.release {
                        if self.launch.armed() {
                            if self.consumer.is_closed() {
                                return Poll::Ready(Err(ProcessStreamOutcome::TransportFailure));
                            }
                            self.launch.disarm();
                        }
                        match release.as_mut().poll(cx) {
                            Poll::Ready(result) => {
                                self.release = None;
                                if self.dropped.is_none() && !self.consumer.is_closed() {
                                    match result {
                                        Ok(output) if output.succeeded() => (),
                                        Ok(_) => return Poll::Ready(Err(ProcessStreamOutcome::TransportFailure)),
                                        Err(error) => return Poll::Ready(Err(step_failure(error, absolute_expired))),
                                    }
                                }
                            }
                            Poll::Pending if boundary == Boundary::Release => return Poll::Pending,
                            Poll::Pending => (),
                        }
                    }
                    self.launch.opening();
                    future.as_mut().poll(cx).map(|result| match result {
                        Ok(value) => Ok(value),
                        Err(error) => Err(step_failure(error, absolute_expired)),
                    })
                }) => {
                    return value;
                }
            }
        }
    }

    pub(super) fn expired(&self, idle: bool) -> ProcessStreamOutcome {
        if self.observed.borrow().ended || self.dropped.is_some() {
            ProcessStreamOutcome::TransportFailure
        } else if idle {
            ProcessStreamOutcome::IdleTimeout
        } else {
            ProcessStreamOutcome::DeadlineExpired
        }
    }
}

pub(super) fn step_failure(
    error: StepError,
    expired: ProcessStreamOutcome,
) -> ProcessStreamOutcome {
    match error {
        StepError::Expired => expired,
        StepError::Failed(_) | StepError::Refused(_) => ProcessStreamOutcome::TransportFailure,
    }
}
