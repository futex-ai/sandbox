//! Bounded direct-argv process execution over Agent37 exec.

mod batch;
mod reader;
mod settings;
mod stream;

pub(crate) use settings::{Mode, Settings, manifest, validate};
pub(crate) use stream::{events, expired};
