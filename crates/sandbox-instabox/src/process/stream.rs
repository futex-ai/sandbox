//! Separate 32-event staging, 16-event delivery, and queue-independent outcomes.

use std::pin::Pin;

use futures_util::{Stream, stream};
use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::Instant,
};

use crate::trusted_runtime::{attempt::Attempt, budget::StepError};

use super::{
    launch::LaunchLease,
    reader::{Reader, Terminal},
    settings::{Observation, Settings},
};

/// Evidence about whether the trusted runner could start the workload.
pub(crate) enum LaunchResult {
    /// The adapter never dispatched permission to start. A step can supply a typed cause.
    BeforeRelease(Option<StepError>),
    /// The provider confirmed that it refused permission to start before it ran.
    ReleaseRefused(StepError),
    /// The workload could have started after release dispatch.
    MayHaveStarted,
}

/// The public process outcome and the launch evidence for private callers.
pub(crate) struct Completion {
    /// The terminal result of the process event stream.
    pub(crate) outcome: ProcessStreamOutcome,
    /// The available proof about release dispatch and refusal.
    pub(crate) launch: LaunchResult,
}

impl Completion {
    fn transport_failure() -> Self {
        Self {
            outcome: ProcessStreamOutcome::TransportFailure,
            launch: LaunchResult::MayHaveStarted,
        }
    }
}

/// A trusted process event. Only the final event carries launch evidence.
pub(crate) enum RunEvent {
    /// An intermediate public process event.
    Event(ProcessStreamEvent),
    /// The final result of the run.
    Finished(Completion),
}

impl RunEvent {
    /// Exposes the event in the public process API.
    pub(crate) fn into_process_event(self) -> ProcessStreamEvent {
        match self {
            Self::Event(event) => event,
            Self::Finished(completion) => ProcessStreamEvent::Outcome(completion.outcome),
        }
    }
}

/// The lazy process stream with its private launch result.
pub(crate) type TrustedProcessStream = Pin<Box<dyn Stream<Item = RunEvent> + Send>>;

pub(super) fn events(attempt: Attempt, settings: Settings) -> TrustedProcessStream {
    let deadline = settings.deadline;
    let idle_timeout = settings.idle_timeout;
    let (consumer, delivery) = mpsc::channel(16);
    let (staged, staging) = mpsc::channel(32);
    let (terminal_sender, terminal) = oneshot::channel();
    let (observed, _) = watch::channel(Observation::default());
    let launch_lease = LaunchLease::new(attempt.clone());
    let launch = async move {
        let _worker = tokio::spawn(async move {
            let idle = Instant::now().checked_add(idle_timeout).unwrap_or(deadline);
            let reader = Reader {
                attempt,
                launch: launch_lease,
                settings,
                staged,
                consumer: consumer.clone(),
                observed,
                idle,
                dropped: None,
                prefix: None,
                acknowledged: false,
                release: None,
            };
            let reader_task = tokio::spawn(reader.run());
            let mut staging = staging;
            while let Some(event) = staging.recv().await {
                if consumer.send(event).await.is_err() {
                    break;
                }
            }
            let result = match reader_task.await {
                Ok(terminal) => terminal,
                Err(_) => Terminal {
                    completion: Completion::transport_failure(),
                    prefix: None,
                },
            };
            let _ = terminal_sender.send(result);
        });
    };
    let receiver = Receiver {
        delivery,
        terminal: Some(terminal),
        final_event: None,
        done: false,
    };
    let stream = stream::unfold(
        (receiver, Some(launch)),
        |(mut receiver, launch)| async move {
            if let Some(launch) = launch {
                launch.await;
            }
            receiver.next().await.map(|event| (event, (receiver, None)))
        },
    );
    Box::pin(stream)
}

struct Receiver {
    delivery: mpsc::Receiver<ProcessStreamEvent>,
    terminal: Option<oneshot::Receiver<Terminal>>,
    final_event: Option<Completion>,
    done: bool,
}

impl Receiver {
    async fn next(&mut self) -> Option<RunEvent> {
        if let Some(completion) = self.final_event.take() {
            self.done = true;
            return Some(RunEvent::Finished(completion));
        }
        if self.done {
            return None;
        }
        if let Some(event) = self.delivery.recv().await {
            return Some(RunEvent::Event(event));
        }
        let terminal = match self.terminal.take() {
            Some(receiver) => receiver.await.ok(),
            None => None,
        }
        .unwrap_or(Terminal {
            completion: Completion::transport_failure(),
            prefix: None,
        });
        if let Some(prefix) = terminal.prefix {
            self.final_event = Some(terminal.completion);
            Some(RunEvent::Event(prefix))
        } else {
            self.done = true;
            Some(RunEvent::Finished(terminal.completion))
        }
    }
}
