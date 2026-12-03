//! Typed capacity and plan facts from the configured InstaBox account.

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
    #[serde(flatten)]
    plan: AccountPlan,
    org_id: Option<String>,
    org: Option<AccountOrganization>,
}

#[derive(Deserialize)]
struct AccountOrganization {
    id: String,
}

/// Plan facts for the account billed by the configured key, when supplied by InstaBox.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountPlan {
    /// Sizes offered by the billed account.
    pub allowed_specs: Option<Vec<AllowedMachineSpec>>,
    /// Whether the account can disable idle suspend.
    pub always_on_allowed: Option<bool>,
    /// Offered idle times. The first and last entries bound the whole-minute choices.
    pub idle_choices_seconds: Option<Vec<u32>>,
}

impl AccountDetails {
    /// Selects the specifications of the account billed by the configured key.
    pub(super) fn billed_specs(self) -> Result<Vec<AllowedMachineSpec>> {
        self.billed_plan()?
            .allowed_specs
            .ok_or(Error::InvalidResponse)
    }

    /// Selects the plan facts of the account billed by the configured key.
    ///
    /// The top-level plan facts describe `org`: the personal org, or the workspace
    /// of a workspace key. A workspace key requires `org` to name that
    /// workspace.
    pub(super) fn billed_plan(self) -> Result<AccountPlan> {
        if let Some(id) = &self.org_id
            && self.org.as_ref().map(|org| &org.id) != Some(id)
        {
            return Err(Error::InvalidResponse);
        }
        Ok(self.plan)
    }
}
