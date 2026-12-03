//! Credentialed runtime routes on the validated InstaBox authority.

use std::fmt;

use crate::error::{Error, Result};

use super::identifiers::valid_machine_id;

/// Typed runtime routes that accept an exact machine identity.
pub enum RuntimeRoute {
    /// Starts one exec on the machine.
    Exec(String),
}

impl RuntimeRoute {
    pub(super) fn path(&self) -> Result<String> {
        match self {
            Self::Exec(id) if valid_machine_id(id) => Ok(format!("/v1/machines/{id}/exec")),
            Self::Exec(_) => Err(Error::InvalidRequest),
        }
    }
}

impl fmt::Debug for RuntimeRoute {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RuntimeRoute::Exec")
    }
}
