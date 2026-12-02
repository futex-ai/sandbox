//! Poll the trusted supervisor and keep cleanup independent of consumer delivery.

use std::{
    future::{Future, poll_fn},
    sync::Arc,
    time::Duration,
};

use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome};
use tokio::{
    sync::{OwnedSemaphorePermit, mpsc},
    time::{Instant, sleep_until},
};

use crate::{
    error::{Error, Result},
    runtime::{Attempt, PollStatus, Session},
};

use super::{batch::Framing, settings::Settings};

const DROP_GRACE: Duration = Duration::from_secs(3);

pub(super) struct Terminal {
    pub(super) outcome: ProcessStreamOutcome,
    pub(super) prefix: Option<ProcessStreamEvent>,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Reserve,
    Start,
    Release,
    Poll,
    Ack,
}

pub(super) struct Reader {
    settings: Settings,
    staged: mpsc::Sender<ProcessStreamEvent>,
    consumer: mpsc::Sender<ProcessStreamEvent>,
    framing: Framing,
    idle: Instant,
    dropped: Option<Instant>,
    opened: bool,
    released: bool,
    ack_opened: bool,
    ack_confirmed: bool,
    permit: Option<OwnedSemaphorePermit>,
}

impl Reader {
    pub(super) fn new(
        id: String,
        settings: Settings,
        staged: mpsc::Sender<ProcessStreamEvent>,
        consumer: mpsc::Sender<ProcessStreamEvent>,
    ) -> Self {
        let idle = Instant::now()
            .checked_add(settings.idle_timeout)
            .unwrap_or(settings.deadline);
        Self {
            settings,
            staged,
            consumer,
            framing: Framing::new(id),
            idle,
            dropped: None,
            opened: false,
            released: false,
            ack_opened: false,
            ack_confirmed: false,
            permit: None,
        }
    }

    pub(super) async fn run(mut self, attempt: Attempt, session: Arc<Session>) -> Terminal {
        let outcome = self.read(&session).await;
        let released = self
            .settings
            .resize
            .as_ref()
            .map_or(self.released, |resize| resize.dispatch.may_have_sent());
        let completed = outcome == ProcessStreamOutcome::Completed;
        if completed && self.settings.resize.is_some() {
            let permit = self.permit.take();
            let _cleanup = tokio::spawn(async move {
                let _permit = permit;
                attempt.abandon().await;
            });
        } else if !released {
            attempt.abandon().await;
        } else {
            let settled = if completed || self.ack_confirmed {
                true
            } else if self.framing.ended && !self.ack_opened {
                session.acknowledge_cleanup().await.is_ok()
            } else if !self.framing.ended
                && self.framing.pid.is_some()
                && self.settings.resize.is_none()
            {
                session.terminate().await.is_ok()
            } else {
                false
            };
            if settled {
                attempt.abandon().await;
            } else {
                let mut attempt = attempt;
                attempt.delegate_cleanup();
                if let Some(permit) = self.permit.take() {
                    let deadline = self.settings.deadline + DROP_GRACE;
                    let _release = tokio::spawn(async move {
                        let _permit = permit;
                        sleep_until(deadline).await;
                    });
                }
            }
        }
        Terminal {
            outcome,
            prefix: self.framing.prefix.take(),
        }
    }

    async fn read(&mut self, session: &Session) -> ProcessStreamOutcome {
        match self.read_to_end(session).await {
            Ok(()) => ProcessStreamOutcome::Completed,
            Err(outcome) => outcome,
        }
    }

    async fn read_to_end(
        &mut self,
        session: &Session,
    ) -> std::result::Result<(), ProcessStreamOutcome> {
        let deadline = self.settings.deadline;
        self.permit = Some(
            self.wait(session.reserve(deadline), Phase::Reserve)
                .await?
                .map_err(|error| self.failure(error))?,
        );
        self.known_or_ambiguous(
            session.start(deadline, self.settings.resize.is_some()),
            Phase::Start,
        )
        .await?;
        let mut offset = 0_u64;
        loop {
            let poll = self
                .wait(session.poll(offset, deadline), Phase::Poll)
                .await?
                .map_err(|error| self.failure(error))?;
            offset = offset
                .checked_add(poll.data.len() as u64)
                .ok_or(ProcessStreamOutcome::TransportFailure)?;
            if let Some(outcome) = self.framing.decode(
                &poll.data,
                poll.received,
                &self.settings,
                &self.staged,
                &mut self.idle,
                self.dropped.is_some(),
            ) {
                return Err(outcome);
            }
            match poll.status {
                PollStatus::Ended if self.framing.succeeded() && self.ack_opened => return Ok(()),
                PollStatus::Ended | PollStatus::Failed => {
                    return Err(ProcessStreamOutcome::TransportFailure);
                }
                PollStatus::Running => {}
            }
            if self.framing.hello && !self.released {
                let cutoff = self.settings.release_cutoff().unwrap_or(deadline);
                let dispatch = self
                    .settings
                    .resize
                    .as_ref()
                    .map(|resize| resize.dispatch.clone());
                self.known_or_ambiguous(
                    session.release(cutoff, dispatch.as_deref()),
                    Phase::Release,
                )
                .await?;
            }
            if self.framing.succeeded() && !self.ack_opened {
                self.ack_confirmed = self
                    .known_or_ambiguous(session.acknowledge(deadline), Phase::Ack)
                    .await?;
            }
        }
    }

    async fn known_or_ambiguous(
        &mut self,
        future: impl Future<Output = Result<()>> + Send,
        phase: Phase,
    ) -> std::result::Result<bool, ProcessStreamOutcome> {
        match self.wait(future, phase).await? {
            Ok(()) => Ok(true),
            Err(Error::ExecAmbiguous) => Ok(false),
            Err(error) => Err(self.failure(error)),
        }
    }

    async fn wait<T>(
        &mut self,
        future: impl Future<Output = Result<T>> + Send,
        phase: Phase,
    ) -> std::result::Result<Result<T>, ProcessStreamOutcome> {
        tokio::pin!(future);
        let mut polled = false;
        loop {
            if self.dropped.is_some()
                && (self.framing.pid.is_some() || (phase == Phase::Release && !polled))
            {
                return Err(ProcessStreamOutcome::TransportFailure);
            }
            let deadline = if !self.released && phase != Phase::Release {
                self.settings
                    .release_cutoff()
                    .unwrap_or(self.settings.deadline)
            } else {
                self.settings.deadline
            };
            let cutoff = self.dropped.unwrap_or(self.idle).min(deadline);
            let expired = self.expired(cutoff != deadline);
            tokio::select! {
                biased;
                _ = self.consumer.closed(), if self.dropped.is_none() => {
                    if self.settings.resize.is_some() || !self.opened || self.framing.pid.is_some() || (phase == Phase::Release && !polled) {
                        return Err(ProcessStreamOutcome::TransportFailure);
                    }
                    self.dropped = Some(Instant::now() + DROP_GRACE);
                }
                _ = sleep_until(cutoff) => return Err(expired),
                result = poll_fn(|cx| {
                    polled = true;
                    self.opened |= phase == Phase::Start;
                    self.released |= phase == Phase::Release;
                    self.ack_opened |= phase == Phase::Ack;
                    future.as_mut().poll(cx)
                }) => return Ok(result),
            }
        }
    }

    fn failure(&self, error: Error) -> ProcessStreamOutcome {
        match error {
            Error::DeadlineExpired
            | Error::RuntimeStateConflict {
                state: sandbox_interface::SandboxState::Destroying,
            } => self.expired(false),
            _ => ProcessStreamOutcome::TransportFailure,
        }
    }

    fn expired(&self, idle: bool) -> ProcessStreamOutcome {
        if self.framing.ended || self.dropped.is_some() {
            ProcessStreamOutcome::TransportFailure
        } else if idle {
            ProcessStreamOutcome::IdleTimeout
        } else {
            ProcessStreamOutcome::DeadlineExpired
        }
    }
}
