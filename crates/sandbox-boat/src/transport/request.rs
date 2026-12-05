//! Typed HTTP routes and metadata-only request diagnostics.

use std::{collections::BTreeMap, fmt};

use crate::error::{Error, Result};

/// HTTP methods supported by the Boat control API.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoatHttpMethod {
    /// Non-mutating resource read.
    Get,
    /// Initial resource mutation.
    Post,
    /// Update to an existing resource.
    Patch,
    /// Idempotent resource deletion.
    Delete,
}

/// Routes relative to the fixed, validated `/api/v1` base.
#[derive(Clone, Eq, PartialEq)]
pub enum BoatRoute {
    /// Sandbox create or filtered paginated inventory.
    Sandboxes {
        /// Required provider label matches.
        labels: BTreeMap<String, String>,
        /// Opaque inventory cursor, encoded as a query value.
        cursor: Option<String>,
    },
    /// Exact sandbox identity.
    Sandbox(String),
    /// Port registration for one sandbox.
    SandboxHost(String),
    /// Stop request for one sandbox.
    SandboxStop(String),
    /// One stop operation of one sandbox.
    SandboxStopStatus {
        /// Exact sandbox identity.
        sandbox_id: String,
        /// Exact stop operation identity.
        stop_id: String,
    },
    /// Resume request for one sandbox.
    SandboxResume(String),
    /// Network policy of one sandbox.
    SandboxNetwork(String),
    /// Initial saved-snapshot creation.
    SavedSnapshots,
    /// Saved-snapshot inventory scoped to a literal name prefix.
    SavedSnapshotList(String),
    /// Exact saved-snapshot name.
    SavedSnapshot(String),
    /// Advisory account capacity.
    Limits,
}

/// One provider request. Diagnostics omit its body and route identifiers.
#[derive(Clone)]
pub struct BoatHttpRequest {
    /// Validated operation method.
    pub method: BoatHttpMethod,
    /// Typed route validated before credentials are attached.
    pub route: BoatRoute,
    /// Serialized boundary payload, when required.
    pub body: Option<Vec<u8>>,
    /// Durable create identity sent as `Idempotency-Key`.
    pub idempotency_key: Option<String>,
}

impl BoatHttpRequest {
    /// Constructs one sandbox deletion from its exact target identity.
    pub fn sandbox_delete(id: impl Into<String>) -> Self {
        Self {
            method: BoatHttpMethod::Delete,
            route: BoatRoute::Sandbox(id.into()),
            body: None,
            idempotency_key: None,
        }
    }

    /// Derives the sandbox deletion confirmation from this request's target.
    pub fn delete_confirmation(&self) -> Option<&str> {
        match (self.method, &self.route) {
            (BoatHttpMethod::Delete, BoatRoute::Sandbox(id)) => Some(id),
            _ => None,
        }
    }
}

impl fmt::Debug for BoatHttpRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoatHttpRequest")
            .field("method", &self.method)
            .field("body_bytes", &self.body.as_ref().map(Vec::len))
            .field("has_idempotency_key", &self.idempotency_key.is_some())
            .finish()
    }
}

impl BoatRoute {
    pub(crate) fn path(&self, method: BoatHttpMethod) -> Result<String> {
        let path = match (self, method) {
            (Self::Sandboxes { labels, cursor }, BoatHttpMethod::Get) => {
                let mut query = url::form_urlencoded::Serializer::new(String::new());
                query.append_pair("limit", "200").append_pair("sort", "asc");
                for (key, value) in labels {
                    query.append_pair("label", &format!("{key}={value}"));
                }
                if let Some(cursor) = cursor {
                    query.append_pair("cursor", cursor);
                }
                format!("/sandboxes?{}", query.finish())
            }
            (Self::Sandboxes { labels, cursor }, BoatHttpMethod::Post)
                if labels.is_empty() && cursor.is_none() =>
            {
                "/sandboxes".to_owned()
            }
            (
                Self::Sandbox(id),
                BoatHttpMethod::Get | BoatHttpMethod::Patch | BoatHttpMethod::Delete,
            ) if valid_sandbox_id(id) => {
                format!("/sandboxes/{id}")
            }
            (Self::SandboxHost(id), BoatHttpMethod::Post) if valid_sandbox_id(id) => {
                format!("/sandboxes/{id}/host")
            }
            (Self::SandboxStop(id), BoatHttpMethod::Post) if valid_sandbox_id(id) => {
                format!("/sandboxes/{id}/stop")
            }
            (
                Self::SandboxStopStatus {
                    sandbox_id,
                    stop_id,
                },
                BoatHttpMethod::Get,
            ) if valid_sandbox_id(sandbox_id) && valid_stop_id(stop_id) => {
                format!("/sandboxes/{sandbox_id}/stops/{stop_id}")
            }
            (Self::SandboxResume(id), BoatHttpMethod::Post) if valid_sandbox_id(id) => {
                format!("/sandboxes/{id}/resume")
            }
            (Self::SandboxNetwork(id), BoatHttpMethod::Get) if valid_sandbox_id(id) => {
                format!("/sandboxes/{id}/network")
            }
            (Self::SavedSnapshots, BoatHttpMethod::Post) => "/saved-snapshots".to_owned(),
            (Self::SavedSnapshotList(prefix), BoatHttpMethod::Get)
                if valid_snapshot_name(prefix) =>
            {
                let mut query = url::form_urlencoded::Serializer::new(String::new());
                query.append_pair("namePrefix", prefix);
                format!("/saved-snapshots?{}", query.finish())
            }
            (Self::SavedSnapshot(name), BoatHttpMethod::Get | BoatHttpMethod::Delete)
                if valid_snapshot_name(name) =>
            {
                format!("/saved-snapshots/{name}")
            }
            (Self::Limits, BoatHttpMethod::Get) => "/limits".to_owned(),
            _ => return Err(Error::InvalidRequest),
        };
        Ok(path)
    }
}

pub(crate) fn valid_sandbox_id(id: &str) -> bool {
    id.len() == 11
        && id.starts_with("bx_")
        && id.as_bytes()[3..]
            .iter()
            .all(|byte| b"23456789abcdefghjkmnpqrstuvwxyz".contains(byte))
}

pub(crate) fn valid_stop_id(id: &str) -> bool {
    (1..=255).contains(&id.len())
        && !matches!(id, "." | "..")
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~'))
}

pub(crate) fn valid_snapshot_name(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub(crate) fn valid_snapshot_source(source: &str) -> bool {
    valid_snapshot_name(source) || shared_snapshot_reference(source)
}

pub(crate) fn shared_snapshot_reference(source: &str) -> bool {
    source
        .strip_prefix("bsh_")
        .is_some_and(|code| !code.is_empty())
}
