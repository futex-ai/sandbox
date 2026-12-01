//! Boat sandbox adapter for the provider-neutral capability traits.

#![warn(unreachable_pub)]

pub mod backend;
pub mod catalogue;
pub mod config;
pub mod control;
pub mod error;
pub mod runtime;

mod files;
mod process;
mod runtime_conventions;
pub mod transport;
mod trusted_runtime;

pub use backend::configured::BoatSandboxBackend;
pub use config::{BoatAdapterConfig, BoatProfile};
pub use error::Error as BoatAdapterError;
pub use runtime_conventions::BoatRuntimeConventions;
