//! Boundary envelopes for control operations.

use sandbox_interface::SandboxLifetime;
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

use crate::{
    error::{Error, Result},
    transport::request::BoatRoute,
};

use super::types::{
    BoatCreateSandbox, BoatLabels, BoatSandbox, BoatSavedSnapshot, LIFETIME_LABEL, TTL_LABEL,
};

/// Checks that the snapshot setting agrees with the durable lifetime label.
pub(super) fn create_lifetime_matches_snapshots(request: &BoatCreateSandbox) -> bool {
    let kind = request.labels.get(LIFETIME_LABEL).map(String::as_str);
    if request.snapshots {
        let ttl = request.labels.get(TTL_LABEL).map(String::as_str);
        return kind.and_then(|kind| SandboxLifetime::from_metadata(kind, ttl))
            == Some(SandboxLifetime::IdleAutoPause);
    }
    kind != Some(SandboxLifetime::IdleAutoPause.metadata_kind())
}

#[derive(Deserialize)]
pub(super) struct SandboxEnvelope {
    pub ok: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub sandbox: BoatSandbox,
}

#[derive(Deserialize)]
pub(super) struct CreateEnvelope {
    pub ok: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    #[serde(rename = "ttlSeconds")]
    pub ttl_seconds: u32,
    #[serde(deserialize_with = "create_sandbox")]
    pub sandbox: BoatSandbox,
}

/// Create permits an omitted snapshot flag. A flag that is present must be a boolean.
fn create_sandbox<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BoatSandbox, D::Error> {
    #[derive(Deserialize)]
    struct Sandbox {
        #[serde(default, deserialize_with = "present_snapshots")]
        snapshots: Option<bool>,
        #[serde(flatten)]
        sandbox: BoatSandbox,
    }

    let value = Sandbox::deserialize(deserializer)?;
    Ok(BoatSandbox {
        snapshots: value.snapshots,
        ..value.sandbox
    })
}

fn present_snapshots<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<bool>, D::Error> {
    bool::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ListEnvelope {
    pub ok: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub sandboxes: Vec<BoatSandbox>,
    pub page_info: Option<PageInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PageInfo {
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Deserialize)]
pub(super) struct SnapshotEnvelope {
    pub ok: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub snapshot: BoatSavedSnapshot,
}

#[derive(Deserialize)]
pub(super) struct SaveEnvelope {
    pub ok: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub snapshot: BoatSavedSnapshot,
}

#[derive(Deserialize)]
pub(super) struct SavedDeleted {
    pub ok: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub status: String,
}

pub(super) fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    match serde_json::to_vec(value) {
        Ok(bytes) => Ok(bytes),
        Err(source) => Err(Error::internal_with(source, "encode Boat control request")),
    }
}

pub(super) fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    match serde_json::from_slice(body) {
        Ok(value) => Ok(value),
        Err(_) => Err(Error::InvalidResponse),
    }
}

pub(super) fn decode_mutation<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    match decode(body) {
        Ok(value) => Ok(value),
        Err(_) => Err(Error::DeliveryAmbiguous),
    }
}

pub(super) fn create_route() -> BoatRoute {
    BoatRoute::Sandboxes {
        labels: BoatLabels::new(),
        cursor: None,
    }
}
