//! Runs the pinned helper tests against the local sources and shared writer.

extern crate sandbox_runtime_assets as shared_assets;
extern crate self as sandbox_runtime_assets;

pub use shared_assets::{REGULAR_FILE_CLEANUP, REGULAR_FILE_WRITE};

#[path = "mod.rs"]
mod pinned;

#[path = "../../src/trusted_runtime/mod.rs"]
pub mod trusted_runtime;

mod local_tests;
mod port_guard_tests;
mod terminal_transfer_tests;
