//! Typed capacity data from the configured InstaBox account.

use std::fmt;

use serde::Deserialize;

use crate::error::{Error, Result};

use super::machine::MachineSpec;

/// A size returned in the account's allowed specifications.
#[derive(Clone, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AllowedMachineSpec {
    /// CPU, memory, and disk amounts for this size.
    #[serde(flatten)]
    pub resources: MachineSpec,
    /// GPU count, when the provider reports one.
    pub gpus: Option<u32>,
    /// GPU model, when the provider reports one.
    pub gpu_type: Option<String>,
}

impl fmt::Debug for AllowedMachineSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AllowedMachineSpec")
            .field("resources", &self.resources)
            .field("gpus", &self.gpus)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AccountDetails {
    allowed_specs: Option<Vec<AllowedMachineSpec>>,
    org_id: Option<String>,
    org: Option<AccountOrganization>,
}

#[derive(Deserialize)]
struct AccountOrganization {
    id: String,
}

impl AccountDetails {
    /// Selects the specifications of the account billed by the configured key.
    ///
    /// The top-level sizes describe `org`: the personal org, or the workspace
    /// of a workspace key. A workspace key requires `org` to name that
    /// workspace, so that the sizes cannot describe another account.
    pub(super) fn billed_specs(self) -> Result<Vec<AllowedMachineSpec>> {
        if let Some(id) = &self.org_id
            && self.org.as_ref().map(|org| &org.id) != Some(id)
        {
            return Err(Error::InvalidResponse);
        }
        self.allowed_specs.ok_or(Error::InvalidResponse)
    }
}
