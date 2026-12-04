//! Published Agent37 shapes and exact resource selection.

use sandbox_interface::{ResourceAmount, ResourceUnit, SandboxResources, SandboxSizeSelection};
use serde::{Deserialize, Serialize};

use crate::profile::{Agent37InstanceType, Agent37Profile};

const DECIMAL_GB: u128 = 1_000_000_000;
const SHAPES: [Agent37Shape; 5] = [
    Agent37Shape::TwoByFour,
    Agent37Shape::FourByEight,
    Agent37Shape::FourBySixteen,
    Agent37Shape::FourByThirtyTwo,
    Agent37Shape::EightBySixtyFour,
];

/// Agent37 shape expressed as vCPU by decimal GB of memory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Agent37Shape {
    /// 2 vCPU and 4 GB.
    TwoByFour,
    /// 4 vCPU and 8 GB.
    FourByEight,
    /// 4 vCPU and 16 GB.
    FourBySixteen,
    /// 4 vCPU and 32 GB.
    FourByThirtyTwo,
    /// 8 vCPU and 64 GB, available on virtual machines.
    EightBySixtyFour,
}

/// Exact CPU, memory, and disk values on the wire.
#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Resources {
    cpu: u32,
    memory: u32,
    disk: u32,
}

impl Agent37Shape {
    /// Exact provider size name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TwoByFour => "2x4",
            Self::FourByEight => "4x8",
            Self::FourBySixteen => "4x16",
            Self::FourByThirtyTwo => "4x32",
            Self::EightBySixtyFour => "8x64",
        }
    }

    pub(crate) fn supports_disk(self, instance_type: Agent37InstanceType, disk: u32) -> bool {
        let maximum = match (self, instance_type) {
            (Self::TwoByFour, Agent37InstanceType::Default) => 12,
            (Self::FourByEight, Agent37InstanceType::Default) => 20,
            (Self::FourBySixteen, Agent37InstanceType::Default) => 40,
            (Self::FourByThirtyTwo, Agent37InstanceType::Default) => 80,
            (Self::EightBySixtyFour, Agent37InstanceType::Default) => return false,
            (Self::TwoByFour, _) => 60,
            _ => 100,
        };
        (2..=maximum).contains(&disk)
    }

    fn resources(self, disk: u32) -> Resources {
        let (cpu, memory) = match self {
            Self::TwoByFour => (2, 4),
            Self::FourByEight => (4, 8),
            Self::FourBySixteen => (4, 16),
            Self::FourByThirtyTwo => (4, 32),
            Self::EightBySixtyFour => (8, 64),
        };
        Resources { cpu, memory, disk }
    }

    fn fit(
        self,
        instance_type: Agent37InstanceType,
        disk: u32,
        minimum: &SandboxResources,
    ) -> Option<Resources> {
        let resources = self.resources(disk);
        (self.supports_disk(instance_type, disk)
            && resources.cpu >= minimum.vcpus
            && u128::from(resources.memory) * DECIMAL_GB >= bytes(minimum.memory))
        .then_some(resources)
    }
}

pub(crate) fn select(
    profile: &Agent37Profile,
    selection: Option<&SandboxSizeSelection>,
) -> Option<Resources> {
    match selection {
        None => Some(profile.shape.resources(profile.disk_gb)),
        Some(SandboxSizeSelection::ProviderSize(name)) => SHAPES
            .into_iter()
            .find(|shape| {
                shape.name() == name && shape.supports_disk(profile.instance_type, profile.disk_gb)
            })
            .map(|shape| shape.resources(profile.disk_gb)),
        Some(SandboxSizeSelection::Resources(minimum)) => {
            let disk = requested_disk(minimum.disk)?;
            SHAPES
                .into_iter()
                .find_map(|shape| shape.fit(profile.instance_type, disk, minimum))
        }
    }
}

/// Checks whether the catalogue can support a recorded selection on any profile.
pub(crate) fn supports_selection(selection: &SandboxSizeSelection) -> bool {
    match selection {
        SandboxSizeSelection::ProviderSize(name) => SHAPES.iter().any(|shape| shape.name() == name),
        SandboxSizeSelection::Resources(minimum) => requested_disk(minimum.disk)
            .and_then(|disk| {
                Agent37Shape::EightBySixtyFour.fit(Agent37InstanceType::Vm, disk, minimum)
            })
            .is_some(),
    }
}

fn requested_disk(amount: ResourceAmount) -> Option<u32> {
    u32::try_from(bytes(amount).div_ceil(DECIMAL_GB)).ok()
}

fn bytes(amount: ResourceAmount) -> u128 {
    let bytes_per_unit = match amount.unit {
        ResourceUnit::Bytes => 1,
        ResourceUnit::Megabytes => 1_000_000,
        ResourceUnit::Gigabytes => DECIMAL_GB,
        ResourceUnit::Mebibytes => 1_048_576,
        ResourceUnit::Gibibytes => 1_073_741_824,
    };
    u128::from(amount.amount) * bytes_per_unit
}
