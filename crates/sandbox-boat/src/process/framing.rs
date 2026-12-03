//! Exact outer Boat attachment frames and byte offsets.

use sandbox_interface::ProcessStreamEvent;
use sandbox_runtime_assets::trusted_runtime::{
    lines::Lines,
    process::{EventDecoder, MAX_EVENT_LINE_BYTES},
};
use serde::Deserialize;

use crate::{
    error::{Error, Result},
    runtime::client::decode,
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Outer {
    Attached {
        #[serde(rename = "processId")]
        process: u64,
        #[serde(rename = "stdoutOffset")]
        stdout: u64,
        #[serde(rename = "stderrOffset")]
        stderr: u64,
    },
    Stdout {
        data: String,
        #[serde(rename = "nextOffset")]
        next: u64,
    },
    Stderr {
        data: String,
        #[serde(rename = "nextOffset")]
        next: u64,
    },
    Heartbeat,
    Exit {
        status: String,
        #[serde(rename = "exitCode")]
        code: Option<i32>,
        signal: Option<String>,
        #[serde(rename = "stdoutOffset")]
        stdout: u64,
        #[serde(rename = "stderrOffset")]
        stderr: u64,
    },
    Reconnect {
        #[serde(rename = "stdoutOffset")]
        stdout: u64,
        #[serde(rename = "stderrOffset")]
        stderr: u64,
    },
    Error,
}

pub(super) struct Decoder {
    pub(super) stdout: u64,
    pub(super) stderr: u64,
    pub(super) process: u64,
    inner: Lines,
    events: EventDecoder,
    pub(super) attached: bool,
    pub(super) terminal: Option<bool>,
}

pub(super) struct Batch {
    pub(super) events: Vec<ProcessStreamEvent>,
    pub(super) success: bool,
    pub(super) failure: bool,
}

impl Decoder {
    pub(super) fn new(process: u64, attempt: String) -> Self {
        Self {
            stdout: 0,
            stderr: 0,
            process,
            inner: Lines::default(),
            events: EventDecoder::new(attempt),
            attached: false,
            terminal: None,
        }
    }
    pub(super) fn reconnect(&mut self) -> Result<()> {
        if self.terminal != Some(false) {
            return Err(Error::InvalidResponse);
        }
        self.attached = false;
        self.terminal = None;
        Ok(())
    }
    pub(super) fn outer(&mut self, line: &[u8]) -> Result<Batch> {
        if self.terminal.is_some() {
            return Err(Error::InvalidResponse);
        }
        let mut batch = Batch {
            events: Vec::new(),
            success: false,
            failure: false,
        };
        match decode::<Outer>(line)? {
            Outer::Attached {
                process,
                stdout,
                stderr,
            } if !self.attached
                && process == self.process
                && stdout == self.stdout
                && stderr == self.stderr =>
            {
                self.attached = true;
            }
            Outer::Stdout { data, next } if self.attached => {
                if data.is_empty() || self.stdout.checked_add(data.len() as u64) != Some(next) {
                    return Err(Error::InvalidResponse);
                }
                self.stdout = next;
                let mut bytes = data.as_bytes();
                while !bytes.is_empty() {
                    let line = match self.inner.take(&mut bytes, MAX_EVENT_LINE_BYTES) {
                        Ok(Some(line)) => line,
                        Ok(None) => break,
                        Err(_) => {
                            batch.failure = true;
                            break;
                        }
                    };
                    match self.events.event(&line) {
                        Ok(Some(event)) => batch.events.push(event),
                        Ok(None) => {
                            if self.events.succeeded() {
                                batch.success = true;
                            }
                        }
                        Err(_) => {
                            batch.failure = true;
                            break;
                        }
                    }
                }
            }
            Outer::Stderr { data, next }
                if self.attached && data.is_empty() && next == self.stderr => {}
            Outer::Heartbeat if self.attached => {}
            Outer::Reconnect { stdout, stderr }
                if self.attached && stdout == self.stdout && stderr == self.stderr =>
            {
                self.terminal = Some(false);
            }
            Outer::Exit {
                status,
                code: Some(0),
                signal: None,
                stdout,
                stderr,
            } if self.attached
                && self.events.succeeded()
                && self.inner.empty()
                && status == "exited"
                && stdout == self.stdout
                && stderr == self.stderr =>
            {
                self.terminal = Some(true);
            }
            _ => return Err(Error::InvalidResponse),
        }
        Ok(batch)
    }
}
