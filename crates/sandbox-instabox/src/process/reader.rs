//! Independent provider reader, output arrival time, and cleanup observations.

use std::future::ready;

use futures_util::StreamExt;
use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome};
use tokio::{
    sync::{mpsc::Sender, watch},
    time::Instant,
};

use crate::trusted_runtime::attempt::Attempt;

use super::{
    framing::{Batch, Connection, TerminalFrame, Workload},
    launch::LaunchLease,
    settings::{Counts, Observation, Settings},
    stream::{Completion, LaunchResult},
    wait::{Boundary, Release},
};

pub(super) struct Terminal {
    pub(super) completion: Completion,
    pub(super) prefix: Option<ProcessStreamEvent>,
}

pub(super) struct Reader {
    pub(super) attempt: Attempt,
    pub(super) launch: LaunchLease,
    pub(super) settings: Settings,
    pub(super) staged: Sender<ProcessStreamEvent>,
    pub(super) consumer: Sender<ProcessStreamEvent>,
    pub(super) observed: watch::Sender<Observation>,
    pub(super) idle: Instant,
    pub(super) dropped: Option<Instant>,
    pub(super) release: Option<Release>,
    pub(super) prefix: Option<ProcessStreamEvent>,
    pub(super) acknowledged: bool,
}

type Step<T> = std::result::Result<T, Completion>;

impl Reader {
    pub(super) async fn read(&mut self) -> Completion {
        match self.read_to_end().await {
            Ok(()) => Completion {
                outcome: ProcessStreamOutcome::Completed,
                launch: LaunchResult::MayHaveStarted,
            },
            Err(failure) => failure,
        }
    }

    async fn read_to_end(&mut self) -> Step<()> {
        if self.consumer.is_closed() {
            return Err(self.launch.failure(ProcessStreamOutcome::TransportFailure));
        }
        let attempt = self.attempt.clone();
        let launch = attempt.supervise();
        tokio::pin!(launch);
        if !self
            .wait(launch.as_mut(), Boundary::Provider)
            .await?
            .succeeded()
        {
            return Err(self.launch.failure(ProcessStreamOutcome::TransportFailure));
        }
        let mut workload = Workload::new(attempt.id.clone());
        let mut counts = Counts::new();
        let mut offset = 0;
        loop {
            let opening = attempt.attach(offset);
            tokio::pin!(opening);
            let mut stream = self.wait(opening.as_mut(), Boundary::Provider).await?;
            let mut connection = Connection::new(&attempt.id, offset);
            loop {
                let next = async {
                    let result = stream.next().await.transpose();
                    attempt.classify(result)
                };
                tokio::pin!(next);
                let Some(bytes) = self.wait(next.as_mut(), Boundary::Provider).await? else {
                    break;
                };
                let arrived = Instant::now();
                let mut bytes = bytes.as_slice();
                while !bytes.is_empty() {
                    let batch = match connection.next(&mut bytes, &mut workload) {
                        Ok(batch) => batch,
                        Err(_) => {
                            return Err(self
                                .launch
                                .failure(ProcessStreamOutcome::TransportFailure));
                        }
                    };
                    self.deliver(batch, arrived, &mut counts).await?;
                }
            }
            match connection.finish() {
                Ok(TerminalFrame::End) if self.acknowledged => {
                    if self.release.is_some() {
                        let done = ready(Ok(()));
                        tokio::pin!(done);
                        self.wait(done.as_mut(), Boundary::Release).await?;
                    }
                    return Ok(());
                }
                Ok(TerminalFrame::Reconnect) if !self.launch.armed() => {
                    offset = connection.offset();
                }
                _ => return Err(self.launch.failure(ProcessStreamOutcome::TransportFailure)),
            }
        }
    }

    async fn deliver(&mut self, batch: Batch, arrived: Instant, counts: &mut Counts) -> Step<()> {
        self.observed.send_modify(|value| {
            for event in &batch.events {
                match event {
                    ProcessStreamEvent::Started { pid } if value.pid.is_none() => {
                        value.pid = Some(*pid);
                    }
                    ProcessStreamEvent::Exited { .. } if value.pid.is_some() => {
                        value.ended = true;
                    }
                    _ => (),
                }
            }
        });
        for mut event in batch.events {
            if matches!(&event, ProcessStreamEvent::Stdout(b) | ProcessStreamEvent::Stderr(b) if !b.is_empty())
            {
                let Some(idle) = arrived.checked_add(self.settings.idle_timeout) else {
                    return Err(self.launch.failure(ProcessStreamOutcome::TransportFailure));
                };
                self.idle = idle;
            }
            if let Some(outcome) = counts.capture(&mut event, &self.settings) {
                self.prefix = Some(event);
                return Err(self.launch.failure(outcome));
            }
            if self.staged.try_send(event).is_err() {
                return Err(self
                    .launch
                    .failure(ProcessStreamOutcome::ConsumerBackpressure));
            }
            tokio::task::yield_now().await;
        }
        if batch.failure {
            return Err(self.launch.failure(ProcessStreamOutcome::TransportFailure));
        }
        if batch.live && self.launch.armed() && self.release.is_none() {
            let attempt = self.attempt.clone();
            let request = match attempt.prepare_action("release") {
                Ok(request) => request,
                Err(error) => return Err(self.launch.step_failure(error, self.expired(false))),
            };
            self.release = Some(Box::pin(async move { attempt.run_prepared(request).await }));
        }
        if batch.success {
            let attempt = self.attempt.clone();
            let ack = attempt.run("ack");
            tokio::pin!(ack);
            match self.wait(ack.as_mut(), Boundary::Provider).await {
                Ok(output) if output.succeeded() => self.acknowledged = true,
                Ok(_) => return Err(self.launch.failure(ProcessStreamOutcome::TransportFailure)),
                Err(mut failure) => {
                    failure.outcome = ProcessStreamOutcome::TransportFailure;
                    return Err(failure);
                }
            }
        }
        Ok(())
    }
}
