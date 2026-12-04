//! Root image maintenance with the copied helper wire format.

use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::{ExecClient, ExecTarget, ExecUser},
    trusted_runtime::image::{self, STAGING, Step},
};

use super::bootstrap;

const MEASURE_SOURCE: &str = concat!(
    include_str!("helpers/accounts.py"),
    include_str!("helpers/mounts.py"),
    include_str!("helpers/image_measure.py")
);

pub(crate) async fn scrub(
    exec: &ExecClient,
    target: &ExecTarget,
    step: Step,
    args: &[&str],
    deadline: Instant,
) -> Result<()> {
    let stdout = run(exec, target, step.entry, args, deadline).await?;
    if stdout == step.acknowledgment {
        Ok(())
    } else {
        Err(Error::InvalidExecReply)
    }
}

pub(crate) async fn clean_staging(
    exec: &ExecClient,
    target: &ExecTarget,
    controller: &str,
    workspace: &str,
    deadline: Instant,
) -> Result<()> {
    let home = bootstrap::controller(exec, target, controller, deadline)
        .await?
        .home;
    let stage = bootstrap::staging_root(&home);
    let layout = bootstrap::layout(controller, &home, &stage, workspace)?.parameters();
    scrub(
        exec,
        target,
        STAGING,
        &[layout.controller, layout.staging_root, layout.state_root],
        deadline,
    )
    .await
}

pub(crate) async fn measure(
    exec: &ExecClient,
    target: &ExecTarget,
    workspace: &str,
    deadline: Instant,
) -> Result<u64> {
    let stdout = run(
        exec,
        target,
        "image_measure_retained",
        &["/", workspace],
        deadline,
    )
    .await?;
    image::parse_size(&stdout).ok_or(Error::InvalidExecReply)
}

async fn run(
    exec: &ExecClient,
    target: &ExecTarget,
    entry: &str,
    args: &[&str],
    deadline: Instant,
) -> Result<String> {
    let command = image::root_command(&image::helper_source(MEASURE_SOURCE), entry, args);
    let remaining = deadline.saturating_duration_since(Instant::now());
    let millis = remaining.as_millis();
    if millis == 0 {
        return Err(Error::DeadlineExpired);
    }
    let command = format!(
        "/usr/bin/env -i /usr/bin/timeout --kill-after=2s {}.{:03}s {command}",
        millis / 1000,
        millis % 1000,
    );
    let output = exec.run(target, &command, ExecUser::Root, deadline).await?;
    if Instant::now() >= deadline {
        return Err(Error::DeadlineExpired);
    }
    if output.exit_code != 0 || !output.no_diagnostics() {
        return Err(Error::InvalidExecReply);
    }
    Ok(output.stdout)
}
