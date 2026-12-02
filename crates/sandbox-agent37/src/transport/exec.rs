//! Named Agent37 exec requests with bounded, byte-identical retries.

use std::{sync::Arc, time::Duration};

use reqwest::StatusCode;
use sandbox_interface::SandboxState;
use tokio::{
    sync::OwnedSemaphorePermit,
    time::{Instant, sleep_until, timeout_at},
};

use crate::{
    backend::Agent37Clock,
    control::{ControlApi, InstanceStatus},
    error::{Error, Result},
};

use super::{
    HttpsClient, InstanceId, Response, Route,
    dispatch::ExecDispatch,
    exec_limits::{ExecLimits, InstanceLimits},
    exec_wire::{self, Retry},
};

pub(crate) use super::exec_wire::{ExecUser, HelperOutput, MAX_COMMAND_BYTES};

const RESEND_WINDOW: Duration = Duration::from_secs(299);
const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) struct ExecClient {
    http: HttpsClient,
    control: Arc<dyn ControlApi>,
    limits: ExecLimits,
}

/// A checked runtime route and the original one-shot deadline, if present.
pub(crate) struct ExecTarget {
    id: InstanceId,
    limits: Arc<InstanceLimits>,
    clock: Arc<dyn Agent37Clock>,
    pub(crate) one_shot: Option<u64>,
    allow_wake: bool,
}

impl ExecTarget {
    fn check(&self, deadline: Instant) -> Result<()> {
        if self
            .one_shot
            .is_some_and(|end| self.clock.unix_seconds() >= end)
        {
            return Err(Error::RuntimeStateConflict {
                state: SandboxState::Destroying,
            });
        }
        if Instant::now() >= deadline {
            return Err(Error::DeadlineExpired);
        }
        Ok(())
    }

    fn not_running(&self) -> Error {
        let state = if self.one_shot.is_some() {
            SandboxState::Failed
        } else {
            SandboxState::Paused
        };
        Error::RuntimeStateConflict { state }
    }

    pub(crate) async fn reserve_supervisor(
        &self,
        deadline: Instant,
    ) -> Result<OwnedSemaphorePermit> {
        match timeout_at(deadline, self.limits.supervisors.clone().acquire_owned()).await {
            Ok(Ok(permit)) => Ok(permit),
            Ok(Err(_)) => Err(Error::Unavailable),
            Err(_) => Err(Error::DeadlineExpired),
        }
    }
}

impl ExecClient {
    pub(crate) fn new(http: HttpsClient, control: Arc<dyn ControlApi>) -> Self {
        Self {
            http,
            control,
            limits: ExecLimits::default(),
        }
    }

    pub(crate) fn target(
        &self,
        id: InstanceId,
        clock: Arc<dyn Agent37Clock>,
        one_shot: Option<u64>,
        allow_wake: bool,
    ) -> Result<ExecTarget> {
        let limits = self.limits.for_instance(&id)?;
        Ok(ExecTarget {
            id,
            limits,
            clock,
            one_shot,
            allow_wake,
        })
    }

    pub(crate) async fn run(
        &self,
        target: &ExecTarget,
        command: &str,
        user: ExecUser,
        deadline: Instant,
    ) -> Result<HelperOutput> {
        let response = self
            .send(target, command, user, false, deadline, None)
            .await?;
        exec_wire::foreground(&response.body)
    }

    /// Runs a root command and records whether it could reach the sandbox.
    pub(crate) async fn run_tracked(
        &self,
        target: &ExecTarget,
        command: &str,
        deadline: Instant,
        dispatch: &ExecDispatch,
    ) -> Result<HelperOutput> {
        let response = self
            .send(
                target,
                command,
                ExecUser::Root,
                false,
                deadline,
                Some(dispatch),
            )
            .await?;
        exec_wire::foreground(&response.body)
    }

    pub(crate) async fn start(
        &self,
        target: &ExecTarget,
        command: &str,
        deadline: Instant,
    ) -> Result<()> {
        let response = self
            .send(target, command, ExecUser::Root, true, deadline, None)
            .await?;
        exec_wire::background(&response.body)
    }

    async fn send(
        &self,
        target: &ExecTarget,
        command: &str,
        user: ExecUser,
        background: bool,
        deadline: Instant,
        dispatch: Option<&ExecDispatch>,
    ) -> Result<Response> {
        let body = exec_wire::encode(command, user, background)?;
        let mut resend_until = None;
        let mut ambiguous = false;
        let mut backoff = Duration::from_millis(100);
        loop {
            target.check(deadline)?;
            let send_by = deadline.min(resend_until.unwrap_or(deadline));
            if Instant::now() >= send_by {
                return Err(resend_expired(ambiguous));
            }
            let result = {
                let _permit = match timeout_at(send_by, target.limits.calls.acquire()).await {
                    Ok(Ok(permit)) => permit,
                    Ok(Err(_)) => return Err(Error::Unavailable),
                    Err(_) if send_by == deadline => return Err(Error::DeadlineExpired),
                    Err(_) => return Err(resend_expired(ambiguous)),
                };
                target.check(deadline)?;
                let now = Instant::now();
                if now >= send_by {
                    return Err(resend_expired(ambiguous));
                }
                if dispatch.is_some_and(|dispatch| !dispatch.begin()) {
                    return Err(Error::DeadlineExpired);
                }
                resend_until.get_or_insert(now + RESEND_WINDOW);
                let request = self.http.send(Route::Exec(&target.id), Some(body.clone()));
                timeout_at(deadline.min(now + EXCHANGE_TIMEOUT), request).await
            };
            let retry = match result {
                Ok(Ok(response)) if response.status == StatusCode::OK => return Ok(response),
                Ok(Ok(response)) => match exec_wire::classify(&response) {
                    Ok(retry) => retry,
                    Err(error) => {
                        if !ambiguous
                            && matches!(
                                error,
                                Error::StartRefused { .. } | Error::NotFound | Error::Unauthorized
                            )
                            && let Some(dispatch) = dispatch
                        {
                            dispatch.record_not_started();
                        }
                        return Err(error);
                    }
                },
                Ok(Err(Error::Unavailable)) | Err(_) => Retry::Ambiguous,
                Ok(Err(error)) => return Err(error),
            };
            if !ambiguous
                && retry != Retry::Ambiguous
                && let Some(dispatch) = dispatch
            {
                dispatch.record_not_started();
            }
            ambiguous |= retry == Retry::Ambiguous;
            let retry_by = deadline.min(resend_until.unwrap_or(deadline));
            match retry {
                Retry::NotRunning | Retry::Waking if !target.allow_wake => {
                    return Err(if ambiguous {
                        Error::ExecAmbiguous
                    } else {
                        target.not_running()
                    });
                }
                Retry::Waking => self.wait_for_wake(target, retry_by, backoff).await?,
                _ => {}
            }
            sleep_until((Instant::now() + backoff).min(retry_by)).await;
            backoff = (backoff * 2).min(Duration::from_secs(2));
        }
    }

    async fn wait_for_wake(
        &self,
        target: &ExecTarget,
        cutoff: Instant,
        backoff: Duration,
    ) -> Result<()> {
        let mut observed_waking = false;
        loop {
            target.check(cutoff)?;
            let Ok(row) = timeout_at(cutoff, self.control.inspect(&target.id)).await else {
                return Err(Error::DeadlineExpired);
            };
            match row?.status {
                InstanceStatus::Waking => observed_waking = true,
                InstanceStatus::Running | InstanceStatus::Sleeping if observed_waking => {
                    return Ok(());
                }
                InstanceStatus::Sleeping | InstanceStatus::Stopping | InstanceStatus::Stopped => {
                    return Err(target.not_running());
                }
                InstanceStatus::Failed => {
                    return Err(Error::RuntimeStateConflict {
                        state: SandboxState::Failed,
                    });
                }
                _ => return Err(Error::InvalidRequest),
            }
            sleep_until((Instant::now() + backoff).min(cutoff)).await;
        }
    }
}

fn resend_expired(ambiguous: bool) -> Error {
    if ambiguous {
        Error::ExecAmbiguous
    } else {
        Error::Unavailable
    }
}
