//! Trusted image cleanup and size measurement under one runtime budget.

use std::{sync::LazyLock, time::Duration};

use sandbox_interface::{Error, ProviderRef, Result};
use sandbox_runtime_assets::trusted_runtime::{
    image::{self, Step},
    layout::{DEFAULT_WORKLOAD_USER, DRIVE_PATHS},
};
use tokio::time::{Instant, timeout_at};

use crate::{
    runtime::exec::ExecResult,
    transport::{
        runtime::{ExecCommand, MAX_EXEC_TIMEOUT, RuntimeRequest},
        runtime_route::RuntimeRoute,
    },
    trusted_runtime::layout::{
        DATA_ROOT, PORT_AGENT_CREDENTIAL, PORT_TOKEN_STORE, STAGING_ROOT, STATE, SWAPFILE,
    },
};

use super::{access_gate::AccessPolicy, configured::InstaboxSandboxBackend};

const SCRUB_TIMEOUT: Duration = Duration::from_secs(300);
const REPLY_LIMIT: usize = 64 * 1024;
const EXTENSION: &str = concat!(
    include_str!("../trusted_runtime/helpers/image_ports.py"),
    include_str!("../trusted_runtime/helpers/image_swap.py"),
);

const PORT_TOKENS: Step = Step {
    entry: "image_port_tokens_entry",
    acknowledgment: "__SANDBOX_IMAGE_PORT_TOKENS_REMOVED__",
};
const PORT_AGENT: Step = Step {
    entry: "image_port_agent_entry",
    acknowledgment: "__SANDBOX_IMAGE_PORT_AGENT_PRIVATE__",
};
const SWAP: Step = Step {
    entry: "image_swap_entry",
    acknowledgment: "__SANDBOX_IMAGE_SWAP_ZEROED__",
};

enum Arguments<'a> {
    WithController(&'a [&'a str]),
    Exact(&'a [&'a str]),
}

impl InstaboxSandboxBackend {
    /// The composed source used by both the image loader and real-account tests.
    #[doc(hidden)]
    pub fn image_helper_source() -> &'static str {
        static SOURCE: LazyLock<String> = LazyLock::new(|| image::helper_source(EXTENSION));
        SOURCE.as_str()
    }
}

/// Runs ordered cleanup and returns the full image size from the persistent source.
pub(super) async fn scrub_and_measure(
    backend: &InstaboxSandboxBackend,
    source: &ProviderRef,
) -> Result<u64> {
    let deadline = Instant::now() + SCRUB_TIMEOUT;
    let conventions = backend.config.runtime_conventions();
    let steps = [
        (
            image::SCRUB,
            Arguments::WithController(&[
                DEFAULT_WORKLOAD_USER,
                conventions.image_helper_process_name(),
                conventions.image_agent_process_name(),
                DRIVE_PATHS.mount,
                DRIVE_PATHS.directory,
            ]),
        ),
        (
            image::QUIESCE,
            Arguments::WithController(&[DEFAULT_WORKLOAD_USER]),
        ),
        (PORT_TOKENS, Arguments::Exact(&[STATE, PORT_TOKEN_STORE])),
        (
            PORT_AGENT,
            Arguments::WithController(&[DEFAULT_WORKLOAD_USER, PORT_AGENT_CREDENTIAL]),
        ),
        (
            SWAP,
            Arguments::Exact(&[SWAPFILE, "/proc/swaps", "/usr/sbin/swapoff"]),
        ),
        (
            image::STAGING,
            Arguments::WithController(&[STAGING_ROOT, STATE]),
        ),
    ];
    for (step, arguments) in steps {
        let output = run_helper(
            backend,
            source,
            deadline,
            step.entry,
            arguments,
            Error::ImageScrubFailed,
        )
        .await?;
        if output.normal_stdout() != Some(step.acknowledgment) {
            return Err(Error::ImageScrubFailed);
        }
    }
    let output = run_helper(
        backend,
        source,
        deadline,
        image::MEASURE,
        Arguments::Exact(&["/", DATA_ROOT]),
        Error::ImageSizeUnavailable,
    )
    .await?;
    output
        .normal_stdout()
        .and_then(image::parse_size)
        .ok_or(Error::ImageSizeUnavailable)
}

async fn run_helper(
    backend: &InstaboxSandboxBackend,
    source: &ProviderRef,
    deadline: Instant,
    entry: &str,
    arguments: Arguments<'_>,
    failure: Error,
) -> Result<ExecResult> {
    let access = match backend
        .open_runtime(source, deadline, AccessPolicy::WakeOnUse)
        .await
    {
        Ok(Some(access)) => access,
        Ok(None) | Err(Error::BackendUnavailable { .. }) => return Err(failure),
        Err(error) => return Err(error),
    };
    let Some(runtime) = &backend.runtime else {
        return Err(failure);
    };
    let with_controller;
    let arguments = match arguments {
        Arguments::WithController(rest) => {
            with_controller = [&[access.controller.as_str()], rest].concat();
            with_controller.as_slice()
        }
        Arguments::Exact(arguments) => arguments,
    };
    let command = image::root_command(
        InstaboxSandboxBackend::image_helper_source(),
        entry,
        arguments,
    );
    let Ok(command) = ExecCommand::new(command, None) else {
        return Err(failure);
    };
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(failure);
    }
    let request = RuntimeRequest {
        route: RuntimeRoute::Exec(access.machine),
        command,
        timeout: remaining.min(MAX_EXEC_TIMEOUT),
    };
    let Ok(Ok(bytes)) = timeout_at(deadline, runtime.exec(request, REPLY_LIMIT)).await else {
        return Err(failure);
    };
    match ExecResult::decode(&bytes) {
        Ok(output) if Instant::now() < deadline && output.exit_code == 0 => Ok(output),
        _ => Err(failure),
    }
}

#[cfg(test)]
#[path = "_tests_/image_scrub_budget_tests.rs"]
mod image_scrub_budget_tests;

#[cfg(test)]
#[path = "_tests_/image_scrub_support.rs"]
mod image_scrub_support;

#[cfg(test)]
#[path = "_tests_/image_scrub_tests.rs"]
mod image_scrub_tests;
