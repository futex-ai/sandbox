//! Root loader actions and detached terminal supervisor startup.

use sandbox_interface::{OperationId, TerminalId};
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::{ExecUser, HelperOutput},
    trusted_runtime::{
        command,
        manifest::TerminalSelector,
        terminal_record::{self, TerminalRecord},
    },
};

use super::{Attempt, bootstrap::STATE};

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
        let loader = command::loader(&self.layout()?, &self.id, &self.digest, action, argument);
        self.exec
            .run(&self.target, &loader, ExecUser::Root, cutoff)
            .await
    }

    /// Lets the pinned supervisor remove staging after it loads the launch bundle.
    pub(crate) async fn launch_terminal(mut self, tag: &str, cutoff: Instant) -> Result<()> {
        let Ok(launch) = command::terminal_launch(&self.layout()?, &self.id, &self.digest, tag)
        else {
            self.abandon().await;
            return Err(Error::InvalidRequest);
        };
        if Instant::now() >= cutoff {
            self.abandon().await;
            return Err(Error::DeadlineExpired);
        }
        // A failed start reply can follow dispatch. Keep its bundle available.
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
