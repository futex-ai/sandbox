//! Commands and bounded frames for reads from a detached supervisor's event log.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use thiserror::Error;

use super::{command, layout::RuntimeLayout};

const CHUNK_BYTES: usize = 32 * 1024;
const LOG_LIMIT: u64 = 384 * 1024 * 1024;

/// Leaves time for launch and SSE shutdown before a 600-second exec limit.
pub const MAX_BUDGET: Duration = Duration::from_secs(540);
/// Maximum encoded frame length including its delimiter.
pub const MAX_FRAME_LINE_BYTES: usize = CHUNK_BYTES.div_ceil(3) * 4 + 256;

/// An invalid event-log attach request or response.
#[derive(Debug, Error)]
pub enum AttachError {
    /// The offset or budget is outside the supported range.
    #[error("[sandbox-runtime-assets/attach] invalid attach arguments")]
    InvalidArguments,
    /// The frame is malformed or breaks its attempt's offset sequence.
    #[error("[sandbox-runtime-assets/attach] invalid attach frame")]
    InvalidFrame,
}

/// Reads the event log from an exact position for at most the supplied budget.
pub fn command(
    layout: &RuntimeLayout<'_>,
    attempt: &str,
    digest: &str,
    offset: u64,
    budget: Duration,
) -> Result<String, AttachError> {
    let millis = budget.as_millis();
    if offset > LOG_LIMIT || millis == 0 || budget > MAX_BUDGET {
        return Err(AttachError::InvalidArguments);
    }
    let argument = format!("{offset}:{millis}");
    Ok(command::loader(
        layout,
        attempt,
        digest,
        "attach",
        Some(&argument),
    ))
}

/// A frame from one attachment to a detached supervisor.
pub enum Frame {
    /// Exact event-log bytes beginning at the requested offset.
    Data(Vec<u8>),
    /// The supervisor finished and the event log is drained.
    End,
    /// The attach budget ended. The next attach starts at the decoder's offset.
    Reconnect,
    /// The supervisor identity is gone and the unfinished log is drained.
    Lost,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Data,
    End,
    Reconnect,
    Lost,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireFrame {
    version: u8,
    attempt: String,
    kind: Kind,
    offset: u64,
    data: Option<String>,
}

/// Verifies the frame sequence for one attach command.
pub struct Decoder<'a> {
    attempt: &'a str,
    offset: u64,
    ended: bool,
}

impl<'a> Decoder<'a> {
    /// Starts a connection at the exact position requested of the helper.
    pub fn new(attempt: &'a str, offset: u64) -> Self {
        Self {
            attempt,
            offset,
            ended: false,
        }
    }

    /// Returns the offset of the next unread byte.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// Checks one complete frame without its newline.
    pub fn frame(&mut self, line: &[u8]) -> Result<Frame, AttachError> {
        if self.ended || self.offset > LOG_LIMIT || line.len() >= MAX_FRAME_LINE_BYTES {
            return Err(AttachError::InvalidFrame);
        }
        let Ok(value) = serde_json::from_slice::<WireFrame>(line) else {
            return Err(AttachError::InvalidFrame);
        };
        if value.version != 1 || value.attempt != self.attempt || value.offset != self.offset {
            return Err(AttachError::InvalidFrame);
        }
        if let Kind::Data = value.kind {
            let Some(encoded) = value
                .data
                .filter(|data| data.len() <= CHUNK_BYTES.div_ceil(3) * 4)
            else {
                return Err(AttachError::InvalidFrame);
            };
            let Ok(bytes) = STANDARD.decode(encoded) else {
                return Err(AttachError::InvalidFrame);
            };
            if bytes.is_empty()
                || bytes.len() > CHUNK_BYTES
                || bytes.len() as u64 > LOG_LIMIT - self.offset
            {
                return Err(AttachError::InvalidFrame);
            }
            self.offset += bytes.len() as u64;
            return Ok(Frame::Data(bytes));
        }
        if value.data.is_some() {
            return Err(AttachError::InvalidFrame);
        }
        self.ended = true;
        match value.kind {
            Kind::End => Ok(Frame::End),
            Kind::Reconnect => Ok(Frame::Reconnect),
            Kind::Lost => Ok(Frame::Lost),
            Kind::Data => Err(AttachError::InvalidFrame),
        }
    }
}

#[cfg(test)]
#[path = "_tests_/attach_tests.rs"]
mod attach_tests;
