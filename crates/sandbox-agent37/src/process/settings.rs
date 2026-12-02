//! Shared execution validation, deadlines, and cumulative capture limits.

use std::time::Duration;

use sandbox_interface::{
    BackendStreamProcessRequest, Error, PROCESS_RUN_MAX_ARGV_BYTES, PROCESS_RUN_MAX_DEADLINE,
    PROCESS_RUN_MAX_STREAM_BYTES, PROCESS_STREAM_MAX_DEADLINE, ProcessStreamEvent,
    ProcessStreamOutcome, Result,
};
use tokio::time::Instant;

use crate::trusted_runtime::manifest::Manifest;

const WORKLOAD_EXEC: &str = include_str!("../runtime/helpers/workload_exec.py");

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Stream,
    Collected,
    ReadOnly,
}

pub(crate) struct Settings {
    pub(crate) deadline: Instant,
    pub(super) idle_timeout: Duration,
    stdout_limit: usize,
    stderr_limit: usize,
    combined: Option<usize>,
}

pub(crate) fn validate(request: &BackendStreamProcessRequest, mode: Mode) -> Result<()> {
    request.validate_execution_context()?;
    if request.command.is_empty() {
        return Err(Error::EmptyText { field: "command" });
    }
    let argv_bytes = request
        .args
        .iter()
        .try_fold(request.command.len(), |size, arg| {
            size.checked_add(arg.len())
        });
    if argv_bytes.is_none_or(|bytes| bytes > PROCESS_RUN_MAX_ARGV_BYTES) {
        return Err(Error::CommandTooLarge {
            limit: PROCESS_RUN_MAX_ARGV_BYTES,
        });
    }
    let limits = if matches!(mode, Mode::ReadOnly) {
        [
            ("output_limit", request.stdout_limit),
            ("output_limit", request.stderr_limit),
        ]
    } else {
        [
            ("stdout_limit", request.stdout_limit),
            ("stderr_limit", request.stderr_limit),
        ]
    };
    for (field, length) in limits {
        if length > PROCESS_RUN_MAX_STREAM_BYTES {
            return Err(Error::InvalidLength {
                field,
                minimum: 0,
                maximum: PROCESS_RUN_MAX_STREAM_BYTES,
            });
        }
    }
    let maximum = match mode {
        Mode::Stream => PROCESS_STREAM_MAX_DEADLINE,
        Mode::Collected | Mode::ReadOnly => PROCESS_RUN_MAX_DEADLINE,
    };
    if request.deadline > maximum {
        return Err(Error::InvalidSeconds {
            field: "deadline",
            minimum: 0,
            maximum: maximum.as_secs(),
        });
    }
    if matches!(mode, Mode::Stream)
        && (request.idle_timeout.is_zero() || request.idle_timeout > request.deadline)
    {
        return Err(Error::InvalidProcessIdleTimeout);
    }
    Ok(())
}

impl Settings {
    pub(crate) fn new(
        request: &BackendStreamProcessRequest,
        mode: Mode,
        deadline: Instant,
    ) -> Self {
        Self {
            deadline,
            idle_timeout: request.idle_timeout,
            stdout_limit: request.stdout_limit,
            stderr_limit: request.stderr_limit,
            combined: matches!(mode, Mode::ReadOnly).then_some(request.stdout_limit),
        }
    }
}

/// Change directory after the pinned supervisor has dropped root.
pub(crate) fn manifest(
    request: BackendStreamProcessRequest,
    workspace: String,
    deadline: Instant,
) -> Manifest {
    let cwd = request.cwd.unwrap_or(workspace);
    let mut args: Vec<_> = ["-I", "-S", "-c", WORKLOAD_EXEC]
        .into_iter()
        .map(str::to_owned)
        .collect();
    args.extend([cwd, request.command]);
    args.extend(request.args);
    let timeout = deadline
        .saturating_duration_since(Instant::now())
        .as_millis();
    Manifest::Process {
        command: "/usr/bin/python3".to_owned(),
        args,
        cwd: Some("/".to_owned()),
        envs: request.envs,
        timeout_ms: u64::try_from(timeout).unwrap_or(u64::MAX),
    }
}

#[derive(Default)]
pub(super) struct Counts {
    stdout: usize,
    stderr: usize,
}

impl Counts {
    pub(super) fn capture(
        &mut self,
        event: &mut ProcessStreamEvent,
        settings: &Settings,
    ) -> Option<ProcessStreamOutcome> {
        let combined = self.stdout + self.stderr;
        let (bytes, count, limit, overflow) = match event {
            ProcessStreamEvent::Stdout(bytes) => (
                bytes,
                &mut self.stdout,
                settings.stdout_limit,
                ProcessStreamOutcome::StdoutOverflow,
            ),
            ProcessStreamEvent::Stderr(bytes) => (
                bytes,
                &mut self.stderr,
                settings.stderr_limit,
                ProcessStreamOutcome::StderrOverflow,
            ),
            _ => return None,
        };
        let remaining = limit.saturating_sub(*count).min(
            settings
                .combined
                .map_or(usize::MAX, |limit| limit.saturating_sub(combined)),
        );
        let excess = bytes.len() > remaining;
        bytes.truncate(remaining);
        *count += bytes.len();
        excess.then_some(overflow)
    }
}
