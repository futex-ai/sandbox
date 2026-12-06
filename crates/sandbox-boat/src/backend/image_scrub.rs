//! Trusted Boat image scrub and measurement under one gated call budget.

use std::{sync::LazyLock, time::Duration};

use sandbox_interface::{Error, ProviderRef, Result};
use sandbox_runtime_assets::trusted_runtime::{
    image::{self, Step},
    layout::DRIVE_PATHS,
};
use tokio::time::{Instant, timeout_at};

use crate::{runtime::configured::TrustedHelperCommand, trusted_runtime::layout::LAYOUT};

use super::configured::BoatSandboxBackend;

const SCRUB_TIMEOUT: Duration = Duration::from_secs(300);

const TOKEN_SOURCE: &str = include_str!("../trusted_runtime/helpers/image_token.py");
const TOKEN: Step = Step {
    entry: "image_token_entry",
    acknowledgment: "__SANDBOX_IMAGE_TOKEN_REMOVED__",
};

impl BoatSandboxBackend {
    /// The source sent to the image loader and exercised by the real-UID fixtures.
    #[doc(hidden)]
    pub fn image_helper_source() -> &'static str {
        static SOURCE: LazyLock<String> = LazyLock::new(|| image::helper_source(TOKEN_SOURCE));
        SOURCE.as_str()
    }
}

/// Scrubs and measures the source under a shared deadline for all gated calls.
pub(super) async fn scrub_and_measure(
    backend: &BoatSandboxBackend,
    source: &ProviderRef,
) -> Result<u64> {
    let deadline = Instant::now() + SCRUB_TIMEOUT;
    let layout = LAYOUT.parameters();
    let controller = layout.controller;
    let workload = backend.config.workload_user();
    let conventions = backend.config.runtime_conventions();
    let scrub_arguments = [
        controller,
        workload,
        conventions.image_helper_process_name(),
        conventions.image_agent_process_name(),
        DRIVE_PATHS.mount,
        DRIVE_PATHS.directory,
    ];
    let workload_arguments = [controller, workload];
    let controller_arguments = [controller];
    let staging_arguments = [controller, layout.staging_root, layout.state_root];
    let steps = [
        (image::SCRUB, scrub_arguments.as_slice()),
        (image::QUIESCE, &workload_arguments),
        (TOKEN, &controller_arguments),
        (image::STAGING, &staging_arguments),
    ];
    for (step, arguments) in steps {
        let command = root_command(step.entry, arguments);
        let stdout =
            run_helper(backend, source, deadline, command, Error::ImageScrubFailed).await?;
        if stdout != step.acknowledgment {
            return Err(Error::ImageScrubFailed);
        }
    }
    let command = root_command(image::MEASURE, &[]);
    let output = run_helper(
        backend,
        source,
        deadline,
        command,
        Error::ImageSizeUnavailable,
    )
    .await?;
    image::parse_size(&output).ok_or(Error::ImageSizeUnavailable)
}

fn root_command(entry: &str, arguments: &[&str]) -> TrustedHelperCommand {
    TrustedHelperCommand::new(image::root_command(
        BoatSandboxBackend::image_helper_source(),
        entry,
        arguments,
    ))
}

async fn run_helper(
    backend: &BoatSandboxBackend,
    source: &ProviderRef,
    deadline: Instant,
    command: TrustedHelperCommand,
    failure: Error,
) -> Result<String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(failure);
    }
    let helper = backend.runtime.trusted_helper(source, command, remaining);
    match timeout_at(deadline, helper).await {
        Ok(Ok(output))
            if Instant::now() < deadline && output.normal && output.exit_code == Some(0) =>
        {
            Ok(output.stdout)
        }
        Ok(Err(Error::BackendUnavailable { .. })) | Ok(Ok(_)) | Err(_) => Err(failure),
        Ok(Err(error)) => Err(error),
    }
}

#[cfg(test)]
#[path = "_tests_/image_scrub_tests.rs"]
mod image_scrub_tests;
