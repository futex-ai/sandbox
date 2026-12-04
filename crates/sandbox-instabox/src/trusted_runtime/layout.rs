//! Trusted paths and validated login account for each InstaBox machine.

use sandbox_runtime_assets::trusted_runtime::layout::{
    LayoutError, LayoutParameters, RuntimeLayout,
};

/// Provider login home that the bootstrap makes private.
pub(crate) const HOME: &str = "/data/home";
/// Private controller directory used for native file transfer.
pub(crate) const STAGING_ROOT: &str = "/data/home/.sandbox-instabox";
/// Persistent root state, outside the snapshot's root-disk file view.
pub(crate) const STATE: &str = "/data/.sandbox-instabox";
/// Child of the private state directory that holds port-token records.
pub(crate) const PORT_TOKEN_STORE: &str = "ports";
/// Controller credential for the provider's port agent.
pub(crate) const PORT_AGENT_CREDENTIAL: &str = "/run/instabox-port/agent.json";
/// Swapfile carried by a machine snapshot.
pub(crate) const SWAPFILE: &str = "/data/swapfile";
/// Persistent filesystem that snapshots carry alongside the root filesystem.
pub(crate) const DATA_ROOT: &str = "/data";

/// Checks the machine-reported login account with the adapter's fixed paths.
pub(crate) fn layout(controller: &str) -> Result<RuntimeLayout<'_>, LayoutError> {
    RuntimeLayout::new(LayoutParameters {
        controller,
        controller_home: HOME,
        staging_root: STAGING_ROOT,
        state_root: STATE,
        workspace: "/workspace",
        terminal_schema: "sandbox-instabox-terminal-identity-v1",
        terminal_process_name: "instabox-term",
        write_temp_prefix: ".sandbox-instabox-write-",
    })
}
