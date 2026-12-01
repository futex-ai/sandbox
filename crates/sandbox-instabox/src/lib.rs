//! InstaBox sandbox adapter for the provider-neutral sandbox contract.

#![warn(unreachable_pub)]

mod backend;
mod config;
pub mod control;
mod error;
mod runtime_conventions;
mod size;
pub mod transport;

pub use backend::configured::InstaboxSandboxBackend;
pub use config::{InstaboxAdapterConfig, InstaboxProfile};
pub use error::Error as InstaboxAdapterError;
pub use runtime_conventions::InstaboxRuntimeConventions;
pub use size::InstaboxSize;
