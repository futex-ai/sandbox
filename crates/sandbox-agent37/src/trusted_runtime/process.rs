//! Wire events and ordering checks for a trusted workload supervisor.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::ProcessStreamEvent;
use serde::Deserialize;
use thiserror::Error;

/// Maximum bytes in a trusted event line, including its delimiter.
pub const MAX_EVENT_LINE_BYTES: usize = 64 * 1024;

/// A child event that failed wire or ordering checks.
#[derive(Debug, Error)]
pub enum EventError {
    /// The event is malformed, conflicting, or out of order.
    #[error("[sandbox-runtime-assets/process] invalid trusted process event")]
    InvalidEvent,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Hello,
    Started,
    Stdout,
    Stderr,
    Exited,
    Success,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inner {
    version: u8,
    attempt: String,
    kind: Kind,
    pid: Option<u32>,
    data: Option<String>,
    exit_code: Option<i32>,
    exited: Option<bool>,
}
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Hello,
    Start,
    Running,
    Ended,
    Success,
}

/// Verifies the trusted child event sequence for one attempt.
pub struct EventDecoder {
    attempt: String,
    phase: Phase,
}

impl EventDecoder {
    /// Starts a decoder before the supervisor has sent its greeting.
    pub fn new(attempt: String) -> Self {
        Self {
            attempt,
            phase: Phase::Hello,
        }
    }

    /// Returns whether the supervisor has sent its success event.
    pub fn succeeded(&self) -> bool {
        self.phase == Phase::Success
    }

    /// Checks and advances one complete child event line.
    pub fn event(&mut self, line: &[u8]) -> Result<Option<ProcessStreamEvent>, EventError> {
        let Ok(value) = serde_json::from_slice::<Inner>(line) else {
            return Err(EventError::InvalidEvent);
        };
        if value.version != 1 || value.attempt != self.attempt {
            return Err(EventError::InvalidEvent);
        }
        let event = match value.kind {
            Kind::Hello
                if self.phase == Phase::Hello
                    && value.pid.is_none()
                    && value.data.is_none()
                    && value.exit_code.is_none()
                    && value.exited.is_none() =>
            {
                self.phase = Phase::Start;
                None
            }
            Kind::Started
                if self.phase == Phase::Start
                    && value.pid.is_some_and(|pid| pid > 0)
                    && value.data.is_none()
                    && value.exit_code.is_none()
                    && value.exited.is_none() =>
            {
                self.phase = Phase::Running;
                value.pid.map(|pid| ProcessStreamEvent::Started { pid })
            }
            Kind::Stdout | Kind::Stderr
                if self.phase == Phase::Running
                    && value.pid.is_none()
                    && value.exit_code.is_none()
                    && value.exited.is_none() =>
            {
                let Some(data) = value.data else {
                    return Err(EventError::InvalidEvent);
                };
                let data = match STANDARD.decode(data) {
                    Ok(data) if data.len() <= 16384 => data,
                    _ => return Err(EventError::InvalidEvent),
                };
                Some(if matches!(value.kind, Kind::Stdout) {
                    ProcessStreamEvent::Stdout(data)
                } else {
                    ProcessStreamEvent::Stderr(data)
                })
            }
            Kind::Exited
                if self.phase == Phase::Running && value.pid.is_none() && value.data.is_none() =>
            {
                let (Some(exit_code), Some(exited)) = (value.exit_code, value.exited) else {
                    return Err(EventError::InvalidEvent);
                };
                self.phase = Phase::Ended;
                Some(ProcessStreamEvent::Exited { exit_code, exited })
            }
            Kind::Success
                if self.phase == Phase::Ended
                    && value.pid.is_none()
                    && value.data.is_none()
                    && value.exit_code.is_none()
                    && value.exited.is_none() =>
            {
                self.phase = Phase::Success;
                None
            }
            _ => return Err(EventError::InvalidEvent),
        };
        Ok(event)
    }
}
