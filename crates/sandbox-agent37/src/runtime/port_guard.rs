//! Checks ingress listener ownership with one root exec.

use tokio::time::Instant;

use crate::{
    backend::Agent37SandboxBackend,
    error::{Error, Result},
    runtime_conventions::Agent37RuntimeConventions,
    transport::exec::{ExecClient, ExecTarget, ExecUser},
};

use super::{bootstrap, command};

impl Agent37SandboxBackend {
    /// Joined source for the port ingress listener guard.
    #[doc(hidden)]
    pub const PORT_GUARD_SOURCE: &str = concat!(
        include_str!("helpers/accounts.py"),
        include_str!("helpers/listeners.py"),
        include_str!("helpers/port_guard.py")
    );
}

const PORT_REFUSED: i32 = 65;

/// A port that passed the listener guard.
pub(crate) struct CheckedPort(u16);

impl CheckedPort {
    /// Returns the checked TCP port.
    pub(crate) fn get(&self) -> u16 {
        self.0
    }
}

/// Checks TCP ownership for the port and applies the runtime listener guard.
pub(crate) async fn check_port(
    exec: &ExecClient,
    target: &ExecTarget,
    conventions: &Agent37RuntimeConventions,
    port: u16,
    deadline: Instant,
) -> Result<CheckedPort> {
    let command = command::python(
        Agent37SandboxBackend::PORT_GUARD_SOURCE,
        &[
            conventions.controller_account(),
            conventions.workload_account(),
            bootstrap::STATE,
            &port.to_string(),
        ],
        false,
    );
    let output = exec.run(target, &command, ExecUser::Root, deadline).await?;
    if output.exit_code == PORT_REFUSED {
        return if output.stdout.is_empty() && output.no_diagnostics() {
            Err(Error::ForeignPortListener)
        } else {
            Err(Error::InvalidExecReply)
        };
    }
    bootstrap::checked_exit(&output)?;
    if !output.stdout.is_empty() {
        return Err(Error::InvalidExecReply);
    }
    Ok(CheckedPort(port))
}
