//! Typed control routes and request diagnostics that omit provider data.

use std::{collections::BTreeMap, fmt};

use url::form_urlencoded;

use crate::{
    config::valid_header_token,
    error::{Error, Result},
};

use self::InstaboxHttpMethod::{Delete, Get, Post};
use super::identifiers::{
    valid_machine_id, valid_machine_name, valid_operation_id, valid_snapshot_id,
};

/// HTTP methods supported by the InstaBox control API.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstaboxHttpMethod {
    /// Non-mutating read.
    Get,
    /// Initial mutation.
    Post,
    /// Resource deletion.
    Delete,
}

/// Routes relative to the fixed `/v1` prefix on the configured origin.
#[derive(Clone, Eq, PartialEq)]
pub enum InstaboxRoute {
    /// A page of machine inventory.
    ListMachines {
        /// Exact metadata filters. Each pair must match.
        metadata: BTreeMap<String, String>,
        /// Opaque cursor from the previous page, if any.
        cursor: Option<String>,
        /// Positive page size, if supplied.
        limit: Option<u32>,
    },
    /// Machine creation.
    CreateMachine,
    /// Machine read by ID or name, or machine deletion by ID.
    Machine(String),
    /// Recent operations for one machine ID, with one console line.
    MachineLogs(String),
    /// Suspend by machine ID.
    SuspendMachine(String),
    /// Resume by machine ID.
    ResumeMachine(String),
    /// Snapshot creation by source machine ID.
    MachineSnapshots(String),
    /// Port inventory or private port publication by machine ID.
    MachinePorts(String),
    /// Operation progress read.
    Operation {
        /// Provider operation ID.
        id: String,
        /// Long-poll duration in whole seconds, from 0 to 30.
        wait: u8,
    },
    /// Snapshot inventory.
    Snapshots,
    /// Snapshot read or deletion by ID.
    Snapshot(String),
    /// Account details for the configured key.
    Me,
}

/// One provider request. Diagnostics omit the route, body, and key contents.
#[derive(Clone)]
pub struct InstaboxHttpRequest {
    /// Method validated against the route.
    pub method: InstaboxHttpMethod,
    /// Control route on the configured origin.
    pub route: InstaboxRoute,
    /// Serialized JSON request body, if any.
    pub body: Option<Vec<u8>>,
    /// Idempotency token, required on mutations except port publication.
    pub idempotency_key: Option<String>,
}

impl InstaboxHttpRequest {
    /// Constructs a read request without a body or idempotency key.
    #[must_use]
    pub fn get(route: InstaboxRoute) -> Self {
        Self {
            method: InstaboxHttpMethod::Get,
            route,
            body: None,
            idempotency_key: None,
        }
    }

    pub(super) fn validated_path(&self) -> Result<String> {
        match (self.idempotency_key.as_deref(), self.method, &self.route) {
            (Some(key), _, _) if key.len() <= 200 && valid_header_token(key) => (),
            (None, Get, _) | (None, Post, InstaboxRoute::MachinePorts(_)) => (),
            _ => return Err(Error::InvalidRequest),
        }
        self.route.path(self.method)
    }

    /// Derives confirmation from the target of a validated deletion.
    pub(super) fn delete_confirmation(&self) -> Option<&str> {
        match (self.method, &self.route) {
            (
                InstaboxHttpMethod::Delete,
                InstaboxRoute::Machine(id) | InstaboxRoute::Snapshot(id),
            ) => Some(id),
            _ => None,
        }
    }
}

impl fmt::Debug for InstaboxHttpRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InstaboxHttpRequest")
            .field("method", &self.method)
            .field("body_bytes", &self.body.as_ref().map(Vec::len))
            .field("has_idempotency_key", &self.idempotency_key.is_some())
            .finish()
    }
}

impl InstaboxRoute {
    fn path(&self, method: InstaboxHttpMethod) -> Result<String> {
        let path = match (self, method) {
            (
                Self::ListMachines {
                    metadata,
                    cursor,
                    limit,
                },
                Get,
            ) => {
                return machine_list_path(metadata, cursor.as_deref(), *limit);
            }
            (Self::CreateMachine, Post) => "/machines".to_owned(),
            (Self::Machine(value), Get) if valid_machine_id(value) || valid_machine_name(value) => {
                format!("/machines/{value}")
            }
            (Self::Machine(id), Delete) if valid_machine_id(id) => format!("/machines/{id}"),
            (Self::MachineLogs(id), Get) if valid_machine_id(id) => {
                format!("/machines/{id}/logs?tail=1")
            }
            (Self::SuspendMachine(id), Post) if valid_machine_id(id) => {
                format!("/machines/{id}/suspend")
            }
            (Self::ResumeMachine(id), Post) if valid_machine_id(id) => {
                format!("/machines/{id}/resume")
            }
            (Self::MachineSnapshots(id), Post) if valid_machine_id(id) => {
                format!("/machines/{id}/snapshots")
            }
            (Self::MachinePorts(id), Get | Post) if valid_machine_id(id) => {
                format!("/machines/{id}/ports")
            }
            (Self::Operation { id, wait }, Get) if *wait <= 30 && valid_operation_id(id) => {
                format!("/operations/{id}?wait={wait}")
            }
            (Self::Snapshots, Get) => "/snapshots".to_owned(),
            (Self::Snapshot(id), Get | Delete) if valid_snapshot_id(id) => {
                format!("/snapshots/{id}")
            }
            (Self::Me, Get) => "/me".to_owned(),
            _ => return Err(Error::InvalidRequest),
        };
        Ok(path)
    }
}

fn machine_list_path(
    metadata: &BTreeMap<String, String>,
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Result<String> {
    let mut query = form_urlencoded::Serializer::new(String::new());
    if let Some(limit) = limit {
        if limit == 0 {
            return Err(Error::InvalidRequest);
        }
        query.append_pair("limit", &limit.to_string());
    }
    for (key, value) in metadata {
        if key.is_empty()
            || key.len() > 64
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        {
            return Err(Error::InvalidRequest);
        }
        query.append_pair("metadata", &format!("{key}:{value}"));
    }
    if let Some(cursor) = cursor {
        query.append_pair("cursor", cursor);
    }
    let query = query.finish();
    if query.is_empty() {
        return Ok("/machines".to_owned());
    }
    Ok(format!("/machines?{query}"))
}
