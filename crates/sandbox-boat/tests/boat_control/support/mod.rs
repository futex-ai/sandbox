//! Shared local TLS fixture and typed consumer requests.

pub(super) mod fixture;
pub(super) mod image_fixture;
pub(super) mod image_scrub_fixture;
pub(super) mod requests;
pub(super) mod state;
pub(super) mod wire;

mod capability_routes;
pub(super) mod resumable_fixture;
pub(super) mod resumable_routes;
mod routes;
mod snapshot_routes;
mod tls;

mod runtime_frames;
pub(super) mod runtime_routes;
pub(super) mod runtime_state;
pub(super) mod terminal_fixture;
pub(super) mod terminal_routes;
