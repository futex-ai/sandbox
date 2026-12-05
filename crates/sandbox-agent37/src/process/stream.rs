//! Lazy supervisor launch, separate bounded queues, and an out-of-band outcome.

use std::sync::Arc;

use futures_util::stream;
use sandbox_interface::{ProcessEventStream, ProcessStreamEvent, ProcessStreamOutcome};
use tokio::sync::{mpsc, oneshot};

use crate::{error::Result, runtime::Attempt};

use super::{
    reader::{Reader, Terminal},
    settings::Settings,
};

pub(crate) fn events(attempt: Attempt, settings: Settings) -> Result<ProcessEventStream> {
    let session = Arc::new(attempt.session()?);
    let (consumer, delivery) = mpsc::channel(16);
    let (staged, mut staging) = mpsc::channel(32);
    let (terminal_sender, terminal) = oneshot::channel();
    let launch = async move {
        let _worker = tokio::spawn(async move {
            let reader = Reader::new(session.id.clone(), settings, staged, consumer.clone());
            let reader_task = tokio::spawn(reader.run(attempt, session));
            while let Some(event) = staging.recv().await {
                if consumer.send(event).await.is_err() {
                    break;
                }
            }
            let result = reader_task.await.unwrap_or(Terminal {
                outcome: ProcessStreamOutcome::TransportFailure,
                prefix: None,
            });
            let _ = terminal_sender.send(result);
        });
    };
    let receiver = Receiver {
        delivery,
        terminal: Some(terminal),
        final_event: None,
    };
    Ok(Box::pin(stream::unfold(
        (receiver, Some(launch)),
        |(mut receiver, launch)| async move {
            if let Some(launch) = launch {
                launch.await;
            }
            receiver.next().await.map(|event| (event, (receiver, None)))
        },
    )))
}

pub(crate) fn expired() -> ProcessEventStream {
    Box::pin(stream::iter([ProcessStreamEvent::Outcome(
        ProcessStreamOutcome::DeadlineExpired,
    )]))
}

struct Receiver {
    delivery: mpsc::Receiver<ProcessStreamEvent>,
    terminal: Option<oneshot::Receiver<Terminal>>,
    final_event: Option<ProcessStreamEvent>,
}

impl Receiver {
    async fn next(&mut self) -> Option<ProcessStreamEvent> {
        if let Some(outcome) = self.final_event.take() {
            return Some(outcome);
        }
        if let Some(event) = self.delivery.recv().await {
            return Some(event);
        }
        let terminal = self.terminal.take()?.await.unwrap_or(Terminal {
            outcome: ProcessStreamOutcome::TransportFailure,
            prefix: None,
        });
        let outcome = ProcessStreamEvent::Outcome(terminal.outcome);
        if let Some(prefix) = terminal.prefix {
            self.final_event = Some(outcome);
            Some(prefix)
        } else {
            Some(outcome)
        }
    }
}
