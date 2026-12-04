//! Exact synchronous helper replies and streaming terminal status.

use std::fmt;

use serde::Deserialize;

use crate::error::{Error, Result};

/// Exec output. Diagnostic formatting retains only sizes and exit facts.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExecResult {
    stdout: String,
    stderr: String,
    pub(crate) exit_code: i32,
    timed_out: bool,
    truncated: bool,
    signal: Option<String>,
    #[serde(default)]
    invalid_utf8: bool,
    #[serde(default)]
    oom_killed: bool,
}

impl ExecResult {
    /// Decodes the documented result without retaining provider error text.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self> {
        match serde_json::from_slice(bytes) {
            Ok(output) => Ok(output),
            Err(_) => Err(Error::InvalidResponse),
        }
    }

    /// Returns the exit code when the command exited without interruption.
    pub(crate) fn confirmed_exit_code(&self) -> Option<i32> {
        (!self.timed_out && self.signal.is_none() && !self.oom_killed).then_some(self.exit_code)
    }

    /// Returns helper stdout only for a normal exit with no stderr or lost output.
    pub(crate) fn normal_stdout(&self) -> Option<&str> {
        let normal = self.confirmed_exit_code().is_some()
            && !self.truncated
            && !self.invalid_utf8
            && self.stderr.is_empty();
        normal.then_some(self.stdout.as_str())
    }

    /// Checks the helper took a normal exit without unexpected output.
    pub(crate) fn quiet_exit(&self) -> bool {
        self.normal_stdout() == Some("")
    }

    /// Accepts an empty, successful helper exit.
    pub(crate) fn succeeded(&self) -> bool {
        self.exit_code == 0 && self.quiet_exit()
    }
}

impl fmt::Debug for ExecResult {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExecResult")
            .field("stdout_bytes", &self.stdout.len())
            .field("stderr_bytes", &self.stderr.len())
            .field("exit_code", &self.exit_code)
            .field("timed_out", &self.timed_out)
            .field("truncated", &self.truncated)
            .field("signaled", &self.signal.is_some())
            .field("invalid_utf8", &self.invalid_utf8)
            .field("oom_killed", &self.oom_killed)
            .finish()
    }
}

#[cfg(test)]
#[path = "_tests_/exec_tests.rs"]
mod exec_tests;
