//! Typed InstaBox control requests and response data.

pub mod account;
pub(crate) mod acknowledgment;
pub mod api;
pub mod client;
pub mod creation;
mod deletion;
mod inventory;
pub mod logs;
pub mod machine;
pub mod operation;
pub mod payload;
mod polling;
pub mod ports;
mod refusal;
pub mod snapshots;
mod transition;
