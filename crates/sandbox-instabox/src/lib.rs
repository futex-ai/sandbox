//! InstaBox sandbox adapter for the provider-neutral sandbox contract.

#![warn(unreachable_pub)]

mod backend;
mod config;
pub mod control;
mod error;
mod files;
mod process;
mod runtime;
mod runtime_conventions;
mod size;
mod terminal;
pub mod transport;
mod trusted_runtime;

pub use backend::{clock::InstaboxClock, configured::InstaboxSandboxBackend};
pub use config::{InstaboxAdapterConfig, InstaboxProfile};
pub use error::Error as InstaboxAdapterError;
pub use runtime_conventions::InstaboxRuntimeConventions;
pub use size::InstaboxSize;
