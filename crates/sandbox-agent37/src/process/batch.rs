//! Observe a poll's valid prefix before offering its events to the consumer.

use sandbox_interface::{ProcessStreamEvent, ProcessStreamOutcome};
use tokio::{sync::mpsc, time::Instant};

use crate::trusted_runtime::{
    lines::Lines,
    process::{EventDecoder, MAX_EVENT_LINE_BYTES},
};

use super::settings::{Counts, Settings};

pub(super) struct Framing {
    decoder: EventDecoder,
    lines: Lines,
    counts: Counts,
    pub(super) hello: bool,
    pub(super) pid: Option<u32>,
    pub(super) ended: bool,
    pub(super) prefix: Option<ProcessStreamEvent>,
}

impl Framing {
    pub(super) fn new(attempt: String) -> Self {
        Self {
            decoder: EventDecoder::new(attempt),
            lines: Lines::default(),
            counts: Counts::default(),
            hello: false,
            pid: None,
            ended: false,
            prefix: None,
        }
    }

    pub(super) fn succeeded(&self) -> bool {
        self.decoder.succeeded() && self.lines.empty()
    }

    pub(super) fn decode(
        &mut self,
        mut bytes: &[u8],
        receipt: Instant,
        settings: &Settings,
        staged: &mpsc::Sender<ProcessStreamEvent>,
        idle: &mut Instant,
        dropped: bool,
    ) -> Option<ProcessStreamOutcome> {
        let mut batch = Vec::new();
        let mut outcome = None;
        while !bytes.is_empty() {
            if self.decoder.succeeded() {
                outcome.get_or_insert(ProcessStreamOutcome::TransportFailure);
                break;
            }
            let line = match self.lines.take(&mut bytes, MAX_EVENT_LINE_BYTES) {
                Ok(Some(line)) => line,
                Ok(None) => break,
                Err(_) => {
                    outcome.get_or_insert(ProcessStreamOutcome::TransportFailure);
                    break;
                }
            };
            let mut event = match self.decoder.event(&line) {
                Ok(Some(event)) => event,
                Ok(None) => {
                    self.hello = true;
                    continue;
                }
                Err(_) => {
                    outcome.get_or_insert(ProcessStreamOutcome::TransportFailure);
                    break;
                }
            };
            match &event {
                ProcessStreamEvent::Started { pid } => self.pid = Some(*pid),
                ProcessStreamEvent::Exited { .. } => self.ended = true,
                _ => {}
            }
            if outcome.is_some() || dropped {
                continue;
            }
            if matches!(&event, ProcessStreamEvent::Stdout(data) | ProcessStreamEvent::Stderr(data) if !data.is_empty())
            {
                *idle = receipt
                    .checked_add(settings.idle_timeout)
                    .unwrap_or(settings.deadline);
            }
            if let Some(overflow) = self.counts.capture(&mut event, settings) {
                if matches!(&event, ProcessStreamEvent::Stdout(data) | ProcessStreamEvent::Stderr(data) if !data.is_empty())
                {
                    self.prefix = Some(event);
                }
                outcome = Some(overflow);
            } else {
                match staged.try_reserve() {
                    Ok(permit) => batch.push((permit, event)),
                    Err(_) => outcome = Some(ProcessStreamOutcome::ConsumerBackpressure),
                }
            }
        }
        for (permit, event) in batch {
            permit.send(event);
        }
        outcome
    }
}
