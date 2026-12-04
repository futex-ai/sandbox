//! Backend composition over the InstaBox control client.

pub(crate) mod access_gate;
mod capacity;
pub(super) mod configured;
mod files;
mod identity;
mod ingress;
mod lifecycle;
mod mapping;
mod processes;
mod resumable;
mod snapshots;
mod spec_refusal;
mod terminals;
mod validation;
mod wake;
