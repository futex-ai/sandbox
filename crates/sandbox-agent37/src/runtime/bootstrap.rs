//! Controller identity, pinned bootstrap, and provider-specific runtime checks.

use serde::Deserialize;
use tokio::time::Instant;

use crate::{
    backend::{Agent37SandboxBackend, MANAGED_TOKEN_OVERRIDE},
    error::{Error, Result},
    reply,
    transport::exec::{ExecClient, ExecTarget, ExecUser, HelperOutput},
    trusted_runtime::{
        command as pinned,
        layout::{LayoutParameters, RuntimeLayout},
    },
};

use super::{command, resize::SandboxClock};

const CONTROLLER: &str = concat!(
    include_str!("helpers/accounts.py"),
    include_str!("helpers/controller.py")
);

impl Agent37SandboxBackend {
    /// Joined source for the preflight checks before trusted bootstrap.
    #[doc(hidden)]
    pub const BOOTSTRAP_PREFLIGHT_SOURCE: &str = concat!(
        include_str!("helpers/accounts.py"),
        include_str!("helpers/mounts.py"),
        include_str!("helpers/preflight.py")
    );

    /// Joined source for the final checks after trusted bootstrap.
    #[doc(hidden)]
    pub const BOOTSTRAP_CHECKS_SOURCE: &str = concat!(
        include_str!("helpers/accounts.py"),
        include_str!("helpers/mounts.py"),
        include_str!("helpers/listeners.py"),
        include_str!("helpers/watchdog.py"),
        include_str!("helpers/bootstrap_checks.py")
    );
}

pub(super) const STATE: &str = "/var/lib/sandbox-runtime";

#[derive(Deserialize)]
pub(super) struct Controller {
    pub(super) home: String,
    pub(super) resize_clock: Option<SandboxClock>,
}

pub(super) fn staging_root(home: &str) -> String {
    format!("{home}/.sandbox-runtime")
}

pub(super) async fn controller(
    exec: &ExecClient,
    target: &ExecTarget,
    name: &str,
    deadline: Instant,
) -> Result<Controller> {
    controller_with_clock(exec, target, name, deadline, false).await
}

pub(super) async fn controller_with_clock(
    exec: &ExecClient,
    target: &ExecTarget,
    name: &str,
    deadline: Instant,
    sample_clock: bool,
) -> Result<Controller> {
    let mut args = vec![name, MANAGED_TOKEN_OVERRIDE];
    if sample_clock {
        args.push("sample-clock");
    }
    let probe = command::python(CONTROLLER, &args, true);
    let output = exec
        .run(target, &probe, ExecUser::Controller, deadline)
        .await?;
    checked_exit(&output)?;
    match reply::decode::<Controller>(output.stdout.as_bytes()) {
        Some(controller)
            if controller.home.len() <= 4096 && !controller.home.chars().any(char::is_control) =>
        {
            Ok(controller)
        }
        _ => Err(Error::RuntimeDefaultAccount),
    }
}

pub(super) fn layout<'a>(
    controller: &'a str,
    home: &'a str,
    stage: &'a str,
    workspace: &'a str,
) -> Result<RuntimeLayout<'a>> {
    match RuntimeLayout::new(LayoutParameters {
        controller,
        controller_home: home,
        staging_root: stage,
        state_root: STATE,
        workspace,
        terminal_schema: "sandbox-terminal-identity-v1",
        terminal_process_name: "sandbox-term",
        write_temp_prefix: ".sandbox-write-",
    }) {
        Ok(layout) => Ok(layout),
        Err(_) => Err(Error::RuntimeSelfCheck),
    }
}

pub(super) fn bootstrap(
    layout: &RuntimeLayout<'_>,
    workload: &str,
    attempt: &str,
    one_shot: Option<u64>,
) -> String {
    let params = layout.parameters();
    let preflight = command::python(
        Agent37SandboxBackend::BOOTSTRAP_PREFLIGHT_SOURCE,
        &[
            params.controller,
            params.controller_home,
            workload,
            params.state_root,
            params.workspace,
            MANAGED_TOKEN_OVERRIDE,
        ],
        true,
    );
    let deadline = one_shot.map_or_else(String::new, |seconds| seconds.to_string());
    let checks = command::python(
        Agent37SandboxBackend::BOOTSTRAP_CHECKS_SOURCE,
        &[
            params.controller,
            workload,
            params.state_root,
            params.workspace,
            &deadline,
        ],
        false,
    );
    let bootstrap = pinned::bootstrap(layout, workload, attempt);
    format!("{preflight} && {bootstrap} && {checks}")
}

pub(super) fn checked_exit(output: &HelperOutput) -> Result<()> {
    if !output.no_diagnostics() {
        return Err(Error::InvalidExecReply);
    }
    match output.exit_code {
        0 => Ok(()),
        60 => Err(Error::RuntimeDefaultAccount),
        61 => Err(Error::RuntimeAccountPrivileges),
        62 => Err(Error::RuntimeListener),
        64 => Err(Error::RuntimeStateConflict {
            state: sandbox_interface::SandboxState::Destroying,
        }),
        _ => Err(Error::RuntimeSelfCheck),
    }
}
