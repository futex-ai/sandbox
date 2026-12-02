//! Valid instance types, regions, and workspace templates.

use std::fmt;

use sandbox_interface::FILE_TRANSFER_PATH_MAX_BYTES;
use serde::{Deserialize, Serialize};

use crate::{
    catalogue::Agent37Shape,
    error::{Error, Result},
};

/// Agent37 compute and isolation type.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent37InstanceType {
    /// gVisor container, available in the US.
    #[default]
    Default,
    /// Virtual machine.
    Vm,
    /// Virtual machine with dedicated CPU cores.
    Performance,
}

/// Region in which Agent37 runs and stores the sandbox.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Agent37Region {
    /// United States.
    #[default]
    Us,
    /// Europe.
    Eu,
    /// India.
    ApSouth,
}

/// Deployment-owned template, storage, and compute defaults.
#[derive(Clone, Eq, PartialEq)]
pub struct Agent37Profile {
    pub(crate) template: String,
    pub(crate) instance_type: Agent37InstanceType,
    pub(crate) region: Agent37Region,
    pub(crate) shape: Agent37Shape,
    pub(crate) disk_gb: u32,
    pub(crate) mount_path: String,
}

impl Agent37Profile {
    /// Validates the template and default resources, with the disk at /workspace.
    pub fn new(
        template: impl Into<String>,
        instance_type: Agent37InstanceType,
        region: Agent37Region,
        shape: Agent37Shape,
        disk_gb: u32,
    ) -> Result<Self> {
        let template = template.into();
        if !valid_template(&template) {
            return Err(Error::InvalidTemplate);
        }
        if instance_type == Agent37InstanceType::Default && region != Agent37Region::Us {
            return Err(Error::UnsupportedRegion);
        }
        if !shape.supports_disk(instance_type, disk_gb) {
            return Err(Error::UnsupportedProfileSize);
        }
        Ok(Self {
            template,
            instance_type,
            region,
            shape,
            disk_gb,
            mount_path: "/workspace".to_owned(),
        })
    }

    /// Sets the canonical absolute path for the billed disk outside scrub targets.
    pub fn with_mount_path(mut self, path: impl Into<String>) -> Result<Self> {
        let path = path.into();
        let parent = path.rsplit_once('/').map(|(parent, _)| parent);
        if path.strip_prefix('/').is_none_or(|relative| {
            relative
                .split('/')
                .any(|component| matches!(component, "" | "." | ".."))
        }) || path.contains('\0')
            || path.len() > FILE_TRANSFER_PATH_MAX_BYTES
            || matches!(path.as_str(), "/tmp" | "/var/tmp")
            || matches!(parent, Some("/tmp" | "/var/tmp"))
        {
            return Err(Error::InvalidMountPath);
        }
        self.mount_path = path;
        Ok(self)
    }
}

impl fmt::Debug for Agent37Profile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Agent37Profile")
            .field("instance_type", &self.instance_type)
            .field("region", &self.region)
            .field("shape", &self.shape)
            .field("disk_gb", &self.disk_gb)
            .field("mount_path", &"[redacted]")
            .finish_non_exhaustive()
    }
}

fn valid_template(template: &str) -> bool {
    let Some((name, revision)) = template.split_once('@') else {
        return valid_template_name(template);
    };
    valid_template_name(name)
        && revision.bytes().all(|byte| byte.is_ascii_digit())
        && revision.parse::<u64>().is_ok_and(|revision| revision > 0)
}

pub(crate) fn valid_template_name(name: &str) -> bool {
    (2..=63).contains(&name.len())
        && !name.starts_with("agent37-")
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}
