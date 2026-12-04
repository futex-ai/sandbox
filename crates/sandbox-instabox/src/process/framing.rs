//! Exact attached log offsets and the nested trusted workload protocol.

use sandbox_interface::ProcessStreamEvent;
use sandbox_runtime_assets::trusted_runtime::{
    attach::{self, Frame, MAX_FRAME_LINE_BYTES},
    lines::Lines,
    process::{EventDecoder, MAX_EVENT_LINE_BYTES},
};

use crate::error::{Error, Result};

use super::sse::{self, Event};

#[derive(Clone, Copy)]
pub(super) enum TerminalFrame {
    End,
    Reconnect,
}

pub(super) struct Connection<'a> {
    sse: sse::Decoder,
    lines: Lines,
    frames: attach::Decoder<'a>,
    terminal: Option<TerminalFrame>,
    exited: bool,
}

pub(super) struct Workload {
    lines: Lines,
    events: EventDecoder,
}

#[derive(Default)]
pub(super) struct Batch {
    pub(super) events: Vec<ProcessStreamEvent>,
    pub(super) success: bool,
    pub(super) failure: bool,
    pub(super) live: bool,
}

impl Workload {
    pub(super) fn new(attempt: String) -> Self {
        Self {
            lines: Lines::default(),
            events: EventDecoder::new(attempt),
        }
    }

    fn take(&mut self, mut bytes: &[u8], batch: &mut Batch) -> Result<()> {
        while !bytes.is_empty() {
            let line = match self.lines.take(&mut bytes, MAX_EVENT_LINE_BYTES) {
                Ok(Some(line)) => line,
                Ok(None) => break,
                Err(_) => return Err(Error::InvalidResponse),
            };
            match self.events.event(&line) {
                Ok(Some(event)) => batch.events.push(event),
                Ok(None) if self.events.succeeded() => batch.success = true,
                Ok(None) => (),
                Err(_) => return Err(Error::InvalidResponse),
            }
        }
        Ok(())
    }
}

impl<'a> Connection<'a> {
    pub(super) fn new(attempt: &'a str, offset: u64) -> Self {
        Self {
            sse: sse::Decoder::default(),
            lines: Lines::default(),
            frames: attach::Decoder::new(attempt, offset),
            terminal: None,
            exited: false,
        }
    }

    pub(super) fn offset(&self) -> u64 {
        self.frames.offset()
    }

    /// Requires the validated final SSE event before allowing EOF or reconnect.
    pub(super) fn finish(&self) -> Result<TerminalFrame> {
        match self.terminal {
            Some(terminal) if self.exited && self.sse.empty() && self.lines.empty() => Ok(terminal),
            _ => Err(Error::InvalidResponse),
        }
    }

    pub(super) fn next(&mut self, bytes: &mut &[u8], workload: &mut Workload) -> Result<Batch> {
        if self.exited {
            return Err(Error::InvalidResponse);
        }
        let mut batch = Batch::default();
        match self.sse.next(bytes)? {
            Some(Event::Stdout(data)) if self.terminal.is_none() => {
                batch.failure = self
                    .decode_stdout(data.as_bytes(), workload, &mut batch)
                    .is_err();
            }
            Some(Event::Exit(result))
                if self.terminal.is_some() && self.lines.empty() && result.succeeded() =>
            {
                self.exited = true;
            }
            None => (),
            _ => return Err(Error::InvalidResponse),
        }
        Ok(batch)
    }

    fn decode_stdout(
        &mut self,
        mut bytes: &[u8],
        workload: &mut Workload,
        batch: &mut Batch,
    ) -> Result<()> {
        while !bytes.is_empty() {
            if self.terminal.is_some() {
                return Err(Error::InvalidResponse);
            }
            let line = match self.lines.take(&mut bytes, MAX_FRAME_LINE_BYTES) {
                Ok(Some(line)) => line,
                Ok(None) => break,
                Err(_) => return Err(Error::InvalidResponse),
            };
            match self.frames.frame(&line) {
                Ok(Frame::Data(data)) => {
                    workload.take(&data, batch)?;
                    batch.live = true;
                }
                Ok(Frame::End) if workload.events.succeeded() && workload.lines.empty() => {
                    self.terminal = Some(TerminalFrame::End);
                }
                Ok(Frame::Reconnect) => self.terminal = Some(TerminalFrame::Reconnect),
                _ => return Err(Error::InvalidResponse),
            }
        }
        Ok(())
    }
}
