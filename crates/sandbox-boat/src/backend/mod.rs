//! Boat implementations of its supported provider-neutral capabilities.

pub mod configured;

pub(crate) mod access_gate;
mod capabilities;
mod capacity;
mod identity;
mod images;
mod ingress;
mod lifecycle;
mod mapping;
mod resumable;
mod resumable_stop;
mod screens;
mod snapshots;
mod terminals;
mod validation;
