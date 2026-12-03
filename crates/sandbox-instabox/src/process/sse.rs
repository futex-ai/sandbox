//! Bounded SSE events from the documented InstaBox exec stream.

use sandbox_runtime_assets::trusted_runtime::lines::Lines;
use serde::Deserialize;

use crate::{
    error::{Error, Result},
    runtime::exec::ExecResult,
};

const MAX_SSE_LINE_BYTES: usize = 1024 * 1024;

enum Kind {
    Stdout,
    Stderr,
    Exit,
    Error,
}

pub(super) enum Event {
    Stdout(String),
    Exit(ExecResult),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    data: String,
}

#[derive(Default)]
pub(super) struct Decoder {
    lines: Lines,
    kind: Option<Kind>,
    data: Option<Vec<u8>>,
}

impl Decoder {
    /// Consumes up to one event. The bytes after its delimiter stay with the caller.
    pub(super) fn next(&mut self, bytes: &mut &[u8]) -> Result<Option<Event>> {
        while !bytes.is_empty() {
            let line = match self.lines.take(bytes, MAX_SSE_LINE_BYTES) {
                Ok(Some(line)) => line,
                Ok(None) => return Ok(None),
                Err(_) => return Err(Error::InvalidResponse),
            };
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            if line.starts_with(b":") {
                continue;
            }
            if line.is_empty() {
                if self.kind.is_none() && self.data.is_none() {
                    continue;
                }
                return self.finish().map(Some);
            }
            let Some(colon) = line.iter().position(|byte| *byte == b':') else {
                return Err(Error::InvalidResponse);
            };
            let key = &line[..colon];
            let value = &line[colon + 1..];
            let value = value.strip_prefix(b" ").unwrap_or(value);
            match key {
                b"event" if self.kind.is_none() => {
                    self.kind = Some(match value {
                        b"stdout" => Kind::Stdout,
                        b"stderr" => Kind::Stderr,
                        b"exit" => Kind::Exit,
                        b"error" => Kind::Error,
                        _ => return Err(Error::InvalidResponse),
                    });
                }
                b"data" if self.data.is_none() => self.data = Some(value.to_vec()),
                _ => return Err(Error::InvalidResponse),
            }
        }
        Ok(None)
    }

    /// Checks that no partial event remains when HTTPS ends.
    pub(super) fn empty(&self) -> bool {
        self.lines.empty() && self.kind.is_none() && self.data.is_none()
    }

    fn finish(&mut self) -> Result<Event> {
        let (Some(kind), Some(data)) = (self.kind.take(), self.data.take()) else {
            return Err(Error::InvalidResponse);
        };
        match kind {
            Kind::Stdout => match serde_json::from_slice::<Output>(&data) {
                Ok(output) if !output.data.is_empty() => Ok(Event::Stdout(output.data)),
                _ => Err(Error::InvalidResponse),
            },
            Kind::Exit => ExecResult::decode(&data).map(Event::Exit),
            Kind::Stderr | Kind::Error => Err(Error::InvalidResponse),
        }
    }
}

#[cfg(test)]
#[path = "_tests_/sse_tests.rs"]
mod sse_tests;
