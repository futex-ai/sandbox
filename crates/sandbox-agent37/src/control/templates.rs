//! One-request snapshot capture and bounded workspace template responses.

use reqwest::StatusCode;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    error::{Error, Result},
    snapshot_name::SnapshotName,
    transport::{HttpsClient, InstanceId, Plane, Route},
};

use super::{client::decode, refusal};

/// Template fields needed to check a snapshot's identity and state.
#[derive(Deserialize)]
pub(crate) struct Template {
    /// Name returned by Agent37, without a revision pin.
    pub(crate) name: String,
    /// Description stored at capture.
    pub(crate) description: Option<String>,
    /// Scope and, for a workspace template, its published state.
    #[serde(flatten)]
    pub(crate) scope: TemplateScope,
}

/// Workspace templates carry revision and state data.
#[derive(Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub(crate) enum TemplateScope {
    /// Template that belongs to the workspace.
    Workspace {
        /// Latest published revision number.
        revision: u64,
        /// Current snapshot state or ready for an ordinary template.
        status: TemplateStatus,
        /// Published revisions when Agent37 includes the list.
        #[serde(default, deserialize_with = "read_revisions")]
        revisions: Option<Vec<TemplateRevision>>,
    },
    /// Template from a different scope.
    #[serde(other)]
    Other,
}

/// Published revision identity retained from a template read.
#[derive(Deserialize)]
pub(crate) struct TemplateRevision {
    /// Revision number in the published list.
    pub(crate) revision: u64,
}

/// Agent37 states for a template created by snapshot capture.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TemplateStatus {
    /// Capture is still saving.
    Saving,
    /// Capture is complete.
    Ready,
    /// Capture failed and retains its identity for deletion.
    Failed,
}

fn read_revisions<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Vec<TemplateRevision>>, D::Error> {
    Vec::deserialize(deserializer).map(Some)
}

#[derive(Serialize)]
struct Capture<'a> {
    name: &'a str,
    description: &'a str,
}

#[derive(Deserialize)]
struct Deletion {
    name: String,
    deleted: bool,
}

/// Reads the named template once.
pub(super) async fn read(client: &HttpsClient, name: &SnapshotName) -> Result<Option<Template>> {
    let response = client.send(Route::InspectTemplate(name), None).await?;
    match response.status {
        StatusCode::OK => {
            let template: Template = decode(&response.body)?;
            if template.name != name.as_str() {
                return Err(Error::Unavailable);
            }
            Ok(Some(template))
        }
        StatusCode::NOT_FOUND => Ok(None),
        _ => Err(refusal::read_failure(Plane::Control, &response)),
    }
}

/// Dispatches one capture and decodes only a 201 response.
pub(super) async fn capture(
    client: &HttpsClient,
    source: &InstanceId,
    name: &SnapshotName,
    description: &str,
) -> Result<Template> {
    let body = match serde_json::to_vec(&Capture {
        name: name.as_str(),
        description,
    }) {
        Ok(body) => body,
        Err(_) => return Err(Error::InvalidRequest),
    };
    let response = client
        .send(Route::CaptureSnapshot(source), Some(body))
        .await?;
    if response.status != StatusCode::CREATED {
        return Err(Error::Unavailable);
    }
    decode(&response.body)
}

/// Deletes the exact template or accepts that it is already gone.
pub(super) async fn delete(client: &HttpsClient, name: &SnapshotName) -> Result<()> {
    let response = client.send(Route::DeleteTemplate(name), None).await?;
    match response.status {
        StatusCode::OK => {
            let deletion: Deletion = decode(&response.body)?;
            if deletion.name != name.as_str() || !deletion.deleted {
                return Err(Error::Unavailable);
            }
            Ok(())
        }
        StatusCode::NOT_FOUND => Ok(()),
        _ => Err(Error::Unavailable),
    }
}
