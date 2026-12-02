//! Sends one scoped control request per lifecycle operation.

use std::collections::HashSet;

use async_trait::async_trait;
use reqwest::StatusCode;
use serde::de::DeserializeOwned;

use crate::{
    error::{Error, Result},
    runtime::CheckedPort,
    snapshot_name::SnapshotName,
    transport::{HttpsClient, InstanceId, Plane, Route},
};

use super::{
    power::{self, PowerAction, PowerOutcome},
    refusal,
    signed_url::{self, SignedUrl},
    templates::{self, Template},
    types::{CreateInstance, Instance, InstanceList},
};

/// HTTP boundary for Agent37 instance operations.
#[async_trait]
pub(crate) trait ControlApi: Send + Sync {
    /// Dispatches one instance create request.
    async fn create(&self, request: &CreateInstance) -> Result<Instance>;
    /// Reads and validates the complete instance inventory.
    async fn list(&self) -> Result<Vec<Instance>>;
    /// Reads the exact requested instance.
    async fn inspect(&self, id: &InstanceId) -> Result<Instance>;
    /// Deletes the exact requested instance.
    async fn destroy(&self, id: &InstanceId) -> Result<()>;
    /// Mints one embed link for the requested instance and checked port.
    async fn signed_url(
        &self,
        id: &InstanceId,
        port: CheckedPort,
        ttl_seconds: u64,
    ) -> Result<SignedUrl>;
    /// Sends one sleep or start request to the exact instance.
    async fn change_power(&self, id: &InstanceId, action: PowerAction) -> Result<PowerOutcome>;
    /// Reads a template by bare name. A missing template returns `None`.
    async fn read_template(&self, name: &SnapshotName) -> Result<Option<Template>>;
    /// Sends one snapshot capture request for the exact source instance.
    async fn capture_snapshot(
        &self,
        source: &InstanceId,
        name: &SnapshotName,
        description: &str,
    ) -> Result<Template>;
    /// Idempotently deletes a template by bare name.
    async fn delete_template(&self, name: &SnapshotName) -> Result<()>;
}

pub(crate) struct ControlClient(pub(crate) HttpsClient);

#[async_trait]
impl ControlApi for ControlClient {
    async fn create(&self, request: &CreateInstance) -> Result<Instance> {
        let body = match serde_json::to_vec(request) {
            Ok(body) => body,
            Err(_) => return Err(Error::InvalidRequest),
        };
        let response = self.0.send(Route::Create, Some(body)).await?;
        if response.status != StatusCode::CREATED {
            return Err(refusal::create_failure(&response));
        }
        decode(&response.body)
    }

    async fn list(&self) -> Result<Vec<Instance>> {
        let response = self.0.send(Route::List, None).await?;
        if response.status != StatusCode::OK {
            return Err(refusal::read_failure(Plane::Control, &response));
        }
        let list: InstanceList = decode(&response.body)?;
        let mut seen = HashSet::with_capacity(list.data.len());
        if list.data.iter().any(|row| !seen.insert(&row.id)) {
            return Err(Error::Unavailable);
        }
        Ok(list.data)
    }

    async fn inspect(&self, id: &InstanceId) -> Result<Instance> {
        let response = self.0.send(Route::Inspect(id), None).await?;
        if response.status != StatusCode::OK {
            return Err(refusal::read_failure(Plane::Control, &response));
        }
        let row: Instance = decode(&response.body)?;
        if row.id != *id {
            return Err(Error::Unavailable);
        }
        Ok(row)
    }

    async fn destroy(&self, id: &InstanceId) -> Result<()> {
        let response = self.0.send(Route::Destroy(id), None).await?;
        match response.status {
            StatusCode::OK | StatusCode::NOT_FOUND => Ok(()),
            _ => Err(refusal::read_failure(Plane::Control, &response)),
        }
    }

    async fn signed_url(
        &self,
        id: &InstanceId,
        port: CheckedPort,
        ttl_seconds: u64,
    ) -> Result<SignedUrl> {
        signed_url::mint(&self.0, id, port, ttl_seconds).await
    }

    async fn change_power(&self, id: &InstanceId, action: PowerAction) -> Result<PowerOutcome> {
        power::change(&self.0, id, action).await
    }

    async fn read_template(&self, name: &SnapshotName) -> Result<Option<Template>> {
        templates::read(&self.0, name).await
    }

    async fn capture_snapshot(
        &self,
        source: &InstanceId,
        name: &SnapshotName,
        description: &str,
    ) -> Result<Template> {
        templates::capture(&self.0, source, name, description).await
    }

    async fn delete_template(&self, name: &SnapshotName) -> Result<()> {
        templates::delete(&self.0, name).await
    }
}

/// Decodes a bounded response without retaining provider-provided diagnostics.
pub(super) fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    match serde_json::from_slice(body) {
        Ok(value) => Ok(value),
        Err(_) => Err(Error::Unavailable),
    }
}
