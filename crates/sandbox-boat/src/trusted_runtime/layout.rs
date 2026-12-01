//! Boat's fixed trusted controller, storage, and terminal conventions.

use sandbox_runtime_assets::trusted_runtime::layout::{LayoutParameters, RuntimeLayout};

/// Root storage owned by the terminal supervisor.
pub(crate) const TERMINAL_STORAGE: &str = "/var/lib/sandbox-boat/terminals";

/// Boat validates its fixed helper layout at compile time.
pub(crate) const LAYOUT: RuntimeLayout<'static> = match RuntimeLayout::new(LayoutParameters {
    controller: "user",
    controller_home: "/home/user",
    staging_root: "/home/user/.sandbox-boat",
    state_root: "/var/lib/sandbox-boat",
    workspace: "/workspace",
    terminal_storage: TERMINAL_STORAGE,
    terminal_schema: "sandbox-boat-terminal-identity-v1",
    terminal_process_name: "boat-terminal",
    write_temp_prefix: ".sandbox-boat-write-",
}) {
    Ok(layout) => layout,
    Err(_) => unreachable!(),
};
