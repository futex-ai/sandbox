//! Root loader actions and detached terminal supervisor startup.

use sandbox_interface::{OperationId, TerminalId};
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::{ExecClient, ExecTarget, ExecUser, HelperOutput},
    trusted_runtime::{
        command::{loader, terminal_launch},
        layout::DRIVE_PATHS,
        manifest::TerminalSelector,
        terminal_record::{self, TerminalRecord},
    },
};

use super::{Attempt, bootstrap::STATE, command};

const TOOLS: &str = include_str!("helpers/terminal_tools.py");

/// Executables required by a terminal mutation.
pub(crate) enum TerminalTools {
    /// The terminal login shell.
    Shell,
    /// Process and mount tools used by restored cleanup.
    RestoredCleanup,
}

/// Checks the executable targets as root without running them.
pub(crate) async fn check_terminal_tools(
    exec: &ExecClient,
    target: &ExecTarget,
    tools: TerminalTools,
    cutoff: Instant,
) -> Result<HelperOutput> {
    let args: &[&str] = match tools {
        TerminalTools::Shell => &["", "/bin/bash"],
        TerminalTools::RestoredCleanup => &[
            DRIVE_PATHS.mount,
            "/usr/bin/mountpoint",
            "/usr/bin/umount",
            "/usr/bin/pkill",
            "/usr/bin/pgrep",
        ],
    };
    let command = command::python(TOOLS, args, false);
    exec.run(target, &command, ExecUser::Root, cutoff).await
}

/// Computes the transcript root without provider access.
pub(crate) fn terminal_storage() -> String {
    format!("{STATE}/terminals")
}

impl Attempt {
    /// Runs one pinned action within its adapter-side execution cutoff.
    pub(crate) async fn terminal_action(
        &self,
        action: &str,
        argument: Option<&str>,
        cutoff: Instant,
    ) -> Result<HelperOutput> {
        let command = loader(&self.layout()?, &self.id, &self.digest, action, argument);
        self.exec
            .run(&self.target, &command, ExecUser::Root, cutoff)
            .await
    }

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
        self.exec.start(&self.target, &launch, cutoff).await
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
