//! Boat implementations of its supported provider-neutral capabilities.

pub mod configured;

pub(crate) mod access_gate;
mod capabilities;
mod capacity;
mod deadline_reservations;
mod identity;
mod image_phase;
mod image_scrub;
mod image_source;
mod images;
mod ingress;
mod lifecycle;
mod mapping;
mod resumable;
mod resumable_stop;
mod screens;
mod snapshots;
mod terminal_identity;
mod terminal_operations;
mod terminal_output;
mod terminal_record;
mod terminals;
mod validation;
