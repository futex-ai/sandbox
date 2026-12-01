//! Typed Boat control operations and boundary data.

pub mod api;
pub mod client;
pub mod host;
pub mod network;
pub mod stop;
pub mod types;

mod acknowledgment;
mod deletion;
mod lifecycle;
mod payload;
mod refusal;
mod sandboxes;
mod snapshots;
