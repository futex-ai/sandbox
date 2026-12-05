//! Backend composition over the InstaBox control client.

pub(crate) mod access_gate;
mod capacity;
pub(super) mod clock;
pub(super) mod configured;
mod files;
mod identity;
mod image_phase;
mod image_scrub;
mod image_source;
mod images;
mod ingress;
mod lifecycle;
mod mapping;
mod processes;
mod resumable;
mod screens;
mod snapshots;
mod spec_refusal;
mod terminals;
mod validation;
mod wake;
