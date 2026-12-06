//! Account size eligibility and exact hourly pricing.

use std::collections::HashMap;

use async_trait::async_trait;
use sandbox_interface::{
    ExactDecimal, ResourceAmount, ResourceUnit, Result, SandboxAccountCapacity, SandboxPrice,
    SandboxPriceUnit, SandboxResources, SandboxSizeOffer,
};

use crate::{
    control::account::AllowedMachineSpec,
    error::{Error, Result as AdapterResult},
    size::InstaboxSize,
};

use super::{configured::InstaboxSandboxBackend, mapping};

const PRICE_SCALE: u8 = 15;
const VCPU_PRICE: u64 = 4_000_000_000_000;
const MIB_PRICE: u64 = 2_197_265_625;

#[async_trait]
impl SandboxAccountCapacity for InstaboxSandboxBackend {
    async fn account_capacity(&self) -> Result<Vec<SandboxSizeOffer>> {
        let result = self.control.account_plan().await.and_then(|plan| {
            let specs = plan.allowed_specs.ok_or(Error::InvalidResponse)?;
            offers(specs)
        });
        mapping::control_result(result, self.config.backend_id(), None)
    }
}

fn offers(specs: Vec<AllowedMachineSpec>) -> AdapterResult<Vec<SandboxSizeOffer>> {
    let mut offers = Vec::new();
    let mut disks = HashMap::new();
    for allowed in specs {
        if allowed.gpus.is_some_and(|count| count > 0) || allowed.gpu_type.is_some() {
            continue;
        }
        let spec = allowed.resources;
        let Ok(size) = InstaboxSize::new(spec.vcpus, spec.mem_mib) else {
            return Err(Error::InvalidResponse);
        };
        if spec.persistent_disk_gib == 0 {
            return Err(Error::InvalidResponse);
        }
        let name = size.provider_name();
        if let Some(previous_disk) = disks.insert(name.clone(), spec.persistent_disk_gib) {
            if previous_disk != spec.persistent_disk_gib {
                return Err(Error::InvalidResponse);
            }
            continue;
        }
        offers.push(SandboxSizeOffer {
            provider_size: name,
            resources: SandboxResources {
                vcpus: spec.vcpus,
                memory: ResourceAmount {
                    amount: u64::from(spec.mem_mib),
                    unit: ResourceUnit::Mebibytes,
                },
                disk: ResourceAmount {
                    amount: u64::from(spec.persistent_disk_gib),
                    unit: ResourceUnit::Gibibytes,
                },
            },
            hourly_price: SandboxPrice {
                amount: hourly_amount(size).ok_or(Error::InvalidResponse)?,
                currency: "USD".to_owned(),
                unit: SandboxPriceUnit::Hour,
            },
        });
    }
    Ok(offers)
}

/// Computes both price terms in USD at the same scale before trimming zeros.
fn hourly_amount(size: InstaboxSize) -> Option<ExactDecimal> {
    let cpu = u64::from(size.vcpus()).checked_mul(VCPU_PRICE)?;
    let memory = u64::from(size.mem_mib()).checked_mul(MIB_PRICE)?;
    let mut coefficient = cpu.checked_add(memory)?;
    let mut scale = PRICE_SCALE;
    while scale > 0 && coefficient.is_multiple_of(10) {
        coefficient /= 10;
        scale -= 1;
    }
    Some(ExactDecimal { coefficient, scale })
}
