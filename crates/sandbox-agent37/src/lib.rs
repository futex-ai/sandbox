//! Agent37 Cloud lifecycle for the provider-neutral sandbox interface.

mod backend;
mod catalogue;
mod config;
mod control;
mod error;
mod profile;
mod runtime_conventions;
mod transport;

pub use backend::{Agent37Clock, Agent37SandboxBackend};
pub use catalogue::Agent37Shape;
pub use config::Agent37AdapterConfig;
pub use error::Error as Agent37AdapterError;
pub use profile::{Agent37InstanceType, Agent37Profile, Agent37Region};
pub use runtime_conventions::Agent37RuntimeConventions;
