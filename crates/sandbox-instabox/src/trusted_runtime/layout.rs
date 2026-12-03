//! Trusted paths and validated login account for each InstaBox machine.

use sandbox_runtime_assets::trusted_runtime::layout::{
    LayoutError, LayoutParameters, RuntimeLayout,
};

/// Provider login home that the bootstrap makes private.
pub(crate) const HOME: &str = "/data/home";
/// Persistent root state, outside the snapshot's root-disk file view.
pub(crate) const STATE: &str = "/data/.sandbox-instabox";

/// Checks the machine-reported login account with the adapter's fixed paths.
pub(crate) fn layout(controller: &str) -> Result<RuntimeLayout<'_>, LayoutError> {
    RuntimeLayout::new(LayoutParameters {
        controller,
        controller_home: HOME,
        staging_root: "/data/home/.sandbox-instabox",
        state_root: STATE,
        workspace: "/workspace",
        terminal_schema: "sandbox-instabox-terminal-identity-v1",
        terminal_process_name: "instabox-term",
        write_temp_prefix: ".sandbox-instabox-write-",
    })
}
