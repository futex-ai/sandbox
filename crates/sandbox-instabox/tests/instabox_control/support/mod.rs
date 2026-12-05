//! Local fake InstaBox account served over verified TLS.

mod file_actions;
mod file_routes;
pub(crate) mod file_state;
pub(crate) mod fixture;
pub(crate) mod image_fixture;
pub(crate) mod image_phases;
pub(crate) mod image_routes;
mod machines;
pub(crate) mod one_shot;
pub(crate) mod port_routes;
pub(crate) mod port_tokens;
pub(crate) mod requests;
pub(crate) mod resumable;
mod routes;
pub(crate) mod runtime_frames;
pub(crate) mod runtime_routes;
pub(crate) mod runtime_state;
pub(crate) mod screen_replies;
pub(crate) mod settle;
pub(crate) mod snapshots;
pub(crate) mod state;
pub(crate) mod terminal_fixture;
pub(crate) mod terminal_routes;
mod tls;
pub(crate) mod wire;
