//! InstaBox CPU and memory size identities.

use std::str::FromStr;

use crate::error::{Error, Result};

/// Positive vCPU and MiB counts that identify an InstaBox size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InstaboxSize {
    vcpus: u32,
    mem_mib: u32,
}

impl InstaboxSize {
    /// Constructs a size from positive vCPU and MiB counts.
    pub fn new(vcpus: u32, mem_mib: u32) -> Result<Self> {
        if vcpus == 0 || mem_mib == 0 {
            return Err(Error::InvalidRequest);
        }
        Ok(Self { vcpus, mem_mib })
    }

    /// Number of virtual CPUs.
    #[must_use]
    pub fn vcpus(self) -> u32 {
        self.vcpus
    }

    /// Memory in MiB.
    #[must_use]
    pub fn mem_mib(self) -> u32 {
        self.mem_mib
    }

    /// Canonical name for provider size selection and account offers.
    #[must_use]
    pub fn provider_name(self) -> String {
        format!("{}vcpu-{}mib", self.vcpus, self.mem_mib)
    }
}

impl FromStr for InstaboxSize {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self> {
        let Some((vcpus, memory)) = name.split_once("vcpu-") else {
            return Err(Error::InvalidRequest);
        };
        let Some(mem_mib) = memory.strip_suffix("mib") else {
            return Err(Error::InvalidRequest);
        };
        let (Ok(vcpus), Ok(mem_mib)) = (vcpus.parse(), mem_mib.parse()) else {
            return Err(Error::InvalidRequest);
        };
        let size = Self::new(vcpus, mem_mib)?;
        if size.provider_name() != name {
            return Err(Error::InvalidRequest);
        }
        Ok(size)
    }
}
