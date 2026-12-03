//! Agent37 Cloud adapter for the provider-neutral sandbox interface.
//!
//! Supports lifecycle, resumable lifecycle, saved snapshots, image preparation, processes,
//! files, port ingress, screens, and terminals.

mod backend;
mod catalogue;
mod config;
mod control;
mod error;
mod process;
mod profile;
mod reply;
mod runtime;
mod runtime_conventions;
mod snapshot_name;
mod transport;
#[expect(
    dead_code,
    reason = "unused copied items are WRITE_REVOKED, TERMINAL_DELIVERY_UNKNOWN, \
              RECONCILIATION_FAILED, image::MEASURE, layout::DEFAULT_WORKLOAD_USER, layout::DRIVE_PATHS, \
              RuntimeLayout::terminal_storage_path, and TerminalIdentity::log_path"
)]
mod trusted_runtime;

use sandbox_runtime_assets::{REGULAR_FILE_CLEANUP, REGULAR_FILE_WRITE};

pub use backend::{Agent37Clock, Agent37Pacer, Agent37SandboxBackend};
pub use catalogue::Agent37Shape;
pub use config::Agent37AdapterConfig;
pub use error::Error as Agent37AdapterError;
pub use profile::{Agent37InstanceType, Agent37Profile, Agent37Region};
pub use runtime_conventions::Agent37RuntimeConventions;
