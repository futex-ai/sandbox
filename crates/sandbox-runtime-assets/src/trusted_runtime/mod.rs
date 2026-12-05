//! Provider-neutral trusted Linux helper sources and wire formats.

pub mod attach;
pub mod command;
pub mod exit_codes;
pub mod image;
pub mod layout;
pub mod lines;
pub mod manifest;
pub mod process;
pub mod screen_resize;
pub mod staged;
pub mod terminal_record;

/// Bounds screen resize and confirms when its process group has stopped.
pub const SCREEN_RESIZE_SUPERVISOR: &str = include_str!("helpers/screen_resize_supervisor.py");
