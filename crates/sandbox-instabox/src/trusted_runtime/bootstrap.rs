//! Isolated bootstrap, private bundle delivery, and the InstaBox boundary helper.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_runtime_assets::trusted_runtime::{
    command, image,
    layout::{DEFAULT_WORKLOAD_USER, RuntimeLayout},
};

use crate::{error::Result, transport::runtime::ExecCommand};

const BOUNDARY: &str = include_str!("helpers/boundary.py");

/// Builds the single exec that prepares the attempt and verifies the workload boundary.
pub(super) fn command(
    layout: &RuntimeLayout<'_>,
    attempt: &str,
    bundle: &[u8],
) -> Result<ExecCommand> {
    let controller = layout.parameters().controller;
    let bootstrap =
        command::bootstrap_with_controller_ancestor(layout, DEFAULT_WORKLOAD_USER, attempt);
    let bundle_path = command::staged_path(layout, attempt, "bundle.json");
    let bootstrap_lock = format!("{}/bootstrap-lock", layout.parameters().state_root);
    let boundary = image::root_command(
        BOUNDARY,
        "boundary_entry",
        &[
            controller,
            DEFAULT_WORKLOAD_USER,
            layout.parameters().controller_home,
            &bootstrap_lock,
            "/tmp",
            "/proc/net/tcp",
            "/proc/net/tcp6",
            "/proc/net/unix",
            "/usr/bin/systemctl",
            "/etc/profile.d",
            "/run/instabox-port/agent.json",
            "/run/instabox/secrets",
            "/etc/profile",
            "/etc/bash.bashrc",
            "/etc/environment",
            "/data/home/.bash_profile",
            "/data/home/.bash_login",
            "/data/home/.profile",
            "/data/home/.bashrc",
        ],
    );
    ExecCommand::new(
        format!(
            "{bootstrap} < /dev/null && (set -C < /dev/null; umask 077 < /dev/null; \
             /usr/bin/base64 -d > '{bundle_path}') && {boundary} < /dev/null"
        ),
        Some(STANDARD.encode(bundle)),
    )
}
