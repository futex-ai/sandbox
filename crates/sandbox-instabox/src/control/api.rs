//! Injectable object-safe InstaBox control operations.

use async_trait::async_trait;

use crate::error::Result;

use super::{machine::Machine, operation::Operation};

/// Non-mutating reads of InstaBox control resources.
#[unimock::unimock(api = InstaboxControlApiMock)]
#[async_trait]
pub trait InstaboxControlApi: Send + Sync {
    /// Reads a machine by provider ID or machine name.
    async fn get_machine(&self, id_or_name: &str) -> Result<Machine>;
    /// Reads operation progress with a wait from 0 to 30 whole seconds.
    async fn get_operation(&self, id: &str, wait: u8) -> Result<Operation>;
}
