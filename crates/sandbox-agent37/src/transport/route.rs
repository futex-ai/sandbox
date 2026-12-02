//! Fixed route paths with validated provider identifiers.

use std::time::Duration;

use reqwest::Method;
use serde::Deserialize;

use crate::{error::Error, snapshot_name::SnapshotName};

/// Validated identifier for an Agent37 instance.
#[derive(Clone, Deserialize, Eq, Hash, PartialEq)]
#[serde(try_from = "String")]
pub(crate) struct InstanceId(String);

impl InstanceId {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn into_string(self) -> String {
        self.0
    }
}

impl TryFrom<String> for InstanceId {
    type Error = Error;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        if id.len() != 10
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        {
            return Err(Error::InvalidInstanceId);
        }
        Ok(Self(id))
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Plane {
    Control,
    Exec,
}

/// Supported HTTP operations on Agent37 instances and workspace templates.
#[derive(Clone, Copy)]
pub(crate) enum Route<'a> {
    /// Create an instance.
    Create,
    /// List the instance inventory.
    List,
    /// Read one instance.
    Inspect(&'a InstanceId),
    /// Delete one instance.
    Destroy(&'a InstanceId),
    /// Mints an embed link on the control plane.
    SignedUrl(&'a InstanceId),
    /// Sleep an instance.
    Sleep(&'a InstanceId),
    /// Start an instance.
    Start(&'a InstanceId),
    /// Capture an instance as a workspace template.
    CaptureSnapshot(&'a InstanceId),
    /// Read a workspace template.
    InspectTemplate(&'a SnapshotName),
    /// Delete a workspace template.
    DeleteTemplate(&'a SnapshotName),
    /// Execute a command on an instance.
    Exec(&'a InstanceId),
}

impl Route<'_> {
    pub(crate) fn target(self) -> (Plane, Method, String) {
        match self {
            Self::Create => (Plane::Control, Method::POST, "/v1/instances".to_owned()),
            Self::List => (Plane::Control, Method::GET, "/v1/instances".to_owned()),
            Self::Inspect(id) => (
                Plane::Control,
                Method::GET,
                format!("/v1/instances/{}", id.as_str()),
            ),
            Self::Destroy(id) => (
                Plane::Control,
                Method::DELETE,
                format!("/v1/instances/{}", id.as_str()),
            ),
            Self::SignedUrl(id) => (
                Plane::Control,
                Method::POST,
                format!("/v1/instances/{}/signed-url", id.as_str()),
            ),
            Self::Sleep(id) => (
                Plane::Control,
                Method::POST,
                format!("/v1/instances/{}/sleep", id.as_str()),
            ),
            Self::Start(id) => (
                Plane::Control,
                Method::POST,
                format!("/v1/instances/{}/start", id.as_str()),
            ),
            Self::CaptureSnapshot(id) => (
                Plane::Control,
                Method::POST,
                format!("/v1/instances/{}/snapshot", id.as_str()),
            ),
            Self::InspectTemplate(name) => (
                Plane::Control,
                Method::GET,
                format!("/v1/templates/{}", name.as_str()),
            ),
            Self::DeleteTemplate(name) => (
                Plane::Control,
                Method::DELETE,
                format!("/v1/templates/{}", name.as_str()),
            ),
            Self::Exec(id) => (
                Plane::Exec,
                Method::POST,
                format!("/v1/instances/{}/exec", id.as_str()),
            ),
        }
    }

    pub(crate) fn response_limit(self) -> usize {
        match self {
            Self::List => 16 * 1024 * 1024,
            Self::Exec(_) => 8 * 1024 * 1024,
            _ => 1024 * 1024,
        }
    }

    pub(crate) fn timeout(self, create_timeout_seconds: u32) -> Duration {
        let seconds = match self {
            Self::Create => u64::from(create_timeout_seconds),
            Self::Sleep(_) | Self::Start(_) => 120,
            Self::Exec(_) => 900,
            _ => 60,
        };
        Duration::from_secs(seconds)
    }
}
