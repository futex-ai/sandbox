//! Local fake InstaBox account served over verified TLS.

pub(crate) mod fixture;
mod machines;
pub(crate) mod requests;
pub(crate) mod resumable;
mod routes;
pub(crate) mod runtime_frames;
mod runtime_routes;
pub(crate) mod runtime_state;
pub(crate) mod snapshots;
pub(crate) mod state;
mod tls;
pub(crate) mod wire;
