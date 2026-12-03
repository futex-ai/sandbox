//! Local fake InstaBox account served over verified TLS.

pub(crate) mod fixture;
mod machines;
pub(crate) mod one_shot;
pub(crate) mod requests;
pub(crate) mod resumable;
mod routes;
pub(crate) mod snapshots;
pub(crate) mod state;
mod tls;
pub(crate) mod wire;
