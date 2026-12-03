//! Terminal prerequisites and detached terminal supervisor startup.

use sandbox_interface::{OperationId, TerminalId};
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::{ExecClient, ExecTarget, ExecUser, HelperOutput},
    trusted_runtime::{
        command::terminal_launch,
        layout::DrivePaths,
        manifest::TerminalSelector,
        terminal_record::{self, TerminalRecord},
    },
};

use super::{Attempt, bootstrap::STATE, command};

const TOOLS: &str = concat!(
    include_str!("helpers/accounts.py"),
    include_str!("helpers/terminal_tools.py"),
);
const SHELL: &str = "/bin/bash";
const PKILL: &str = "/usr/bin/pkill";
const PGREP: &str = "/usr/bin/pgrep";

/// Absent drive paths under the private state root for restored terminal cleanup.
pub(crate) const TERMINAL_RESTORE_DRIVE_PATHS: DrivePaths = DrivePaths {
    mount: "/var/lib/sandbox-runtime/no-drive-mount",
    directory: "/var/lib/sandbox-runtime/no-drive-data",
};

/// Executables required by a terminal mutation.
#[derive(Clone, Copy)]
pub(crate) enum TerminalTools {
    /// The terminal login shell.
    Shell,
    /// Process tools used by restored cleanup.
    RestoredCleanup,
}

impl TerminalTools {
    /// Resolves a prerequisite refusal to a fixed executable path.
    pub(crate) fn failed_path(self, exit_code: i32) -> Option<&'static str> {
        match (self, exit_code) {
            (Self::Shell, 90) => Some(SHELL),
            (Self::RestoredCleanup, 91) => Some(PKILL),
            (Self::RestoredCleanup, 92) => Some(PGREP),
            _ => None,
        }
    }
}

/// Checks executable ownership and probes the shell as the workload user.
pub(crate) async fn check_terminal_tools(
    exec: &ExecClient,
    target: &ExecTarget,
    tools: TerminalTools,
    workload: &str,
    cutoff: Instant,
) -> Result<HelperOutput> {
    let args: &[&str] = match tools {
        TerminalTools::Shell => &[workload, SHELL],
        TerminalTools::RestoredCleanup => &["", PKILL, PGREP],
    };
    let command = command::python(TOOLS, args, false);
    exec.run(target, &command, ExecUser::Root, cutoff).await
}

/// Computes the transcript root without provider access.
pub(crate) fn terminal_storage() -> String {
    format!("{STATE}/terminals")
}

impl Attempt {
    /// Lets the pinned supervisor remove staging after it loads the launch bundle.
    pub(crate) async fn launch_terminal(mut self, tag: &str, cutoff: Instant) -> Result<()> {
        let Ok(launch) = terminal_launch(&self.layout()?, &self.id, &self.digest, tag) else {
            self.abandon().await;
            return Err(Error::InvalidRequest);
        };
        if Instant::now() >= cutoff {
            self.abandon().await;
            return Err(Error::DeadlineExpired);
        }
        // An uncertain start can still load the bundle, so keep it available.
        // If the exec is unsent or refused after cleanup is delegated, no
        // supervisor removes the bundle. It stays in private staging until instance deletion.
        self.delegate_cleanup();
        self.exec.start(&self.target, &launch, cutoff, None).await
    }

    /// Validates the reported terminal record against the layout and requested identity.
    pub(crate) fn decode_terminal_record(
        &self,
        stdout: &str,
        terminal_id: TerminalId,
        operation_id: Option<OperationId>,
        expected: Option<&TerminalSelector>,
        prefix: &str,
    ) -> Option<TerminalRecord> {
        terminal_record::decode(
            &self.layout().ok()?,
            stdout,
            terminal_id,
            operation_id,
            expected,
            prefix,
        )
        .ok()
    }
}
