//! Sends one scoped control request per lifecycle operation.

use std::collections::HashSet;

use async_trait::async_trait;
use reqwest::StatusCode;
use serde::de::DeserializeOwned;

use crate::{
    error::{Error, Result},
    runtime::CheckedPort,
    transport::{HttpsClient, InstanceId, Plane, Route},
};

use super::{
    refusal,
    signed_url::{self, SignedUrl},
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
}

/// Decodes a control reply without including its contents in an error.
pub(super) fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    match serde_json::from_slice(body) {
        Ok(value) => Ok(value),
        Err(_) => Err(Error::Unavailable),
    }
}
