//! Source validation and exact snapshot identity checks.

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendSnapshot, Error, OperationId, ProviderRef, Result,
    SnapshotState,
};

use crate::{
    config::canonical,
    control::{Template, TemplateRevision, TemplateScope, TemplateStatus},
    snapshot_name::SnapshotName,
    transport::InstanceId,
};

use super::Agent37SandboxBackend;

const CORRELATION_MAX_BYTES: usize = 256;
const OPERATION_PREFIX: &str = "operation=";

/// Identifies one snapshot capture without exposing its description in diagnostics.
pub(super) struct SnapshotIdentity {
    /// Exact instance used as the capture source.
    pub(super) source: InstanceId,
    /// Bare workspace template name.
    pub(super) name: SnapshotName,
    /// Exact source and correlation text that follows the operation in the description.
    subject: String,
    /// Capture operation that a matching template must record, when the request names one.
    operation: Option<OperationId>,
}

impl Agent37SandboxBackend {
    /// Validates the source and correlation before constructing any provider request.
    ///
    /// The identity accepts a template of any operation, because inventory,
    /// inspection, and deletion requests carry no operation ID.
    pub(super) fn snapshot_identity(
        &self,
        source: &ProviderRef,
        correlation: &str,
    ) -> Result<SnapshotIdentity> {
        let source = self.instance_id(source)?;
        if !canonical(correlation) || correlation.len() > CORRELATION_MAX_BYTES {
            return Err(Error::InvalidLength {
                field: "correlation_name",
                minimum: 1,
                maximum: CORRELATION_MAX_BYTES,
            });
        }
        let name = SnapshotName::derive(&self.config, &source, correlation);
        let subject = format!("source={} correlation={correlation}", source.as_str());
        Ok(SnapshotIdentity {
            source,
            name,
            subject,
            operation: None,
        })
    }

    /// Validates a capture request and requires templates to record its exact operation.
    pub(super) fn capture_identity(
        &self,
        request: &BackendCreateSnapshotRequest,
    ) -> Result<SnapshotIdentity> {
        let mut identity =
            self.snapshot_identity(&request.source_provider_ref, &request.correlation_name)?;
        identity.operation = Some(request.operation_id);
        Ok(identity)
    }

    /// Checks whether a template read proves the requested snapshot identity.
    pub(super) fn proves_snapshot_identity(
        &self,
        name: &SnapshotName,
        template: &Template,
    ) -> bool {
        let Some((source, correlation)) = template
            .description
            .as_deref()
            .and_then(split_description)
            .and_then(|(_, subject)| subject.strip_prefix("source="))
            .and_then(|subject| subject.split_once(" correlation="))
        else {
            return false;
        };
        let Ok(identity) = self.snapshot_identity(&ProviderRef::new(source), correlation) else {
            return false;
        };
        identity.name.as_str() == name.as_str() && identity.observed(template).is_some()
    }
}

impl SnapshotIdentity {
    /// Returns the exact description that a capture of this operation stores.
    pub(super) fn description(&self, operation: OperationId) -> String {
        format!("{OPERATION_PREFIX}{operation} {}", self.subject)
    }

    /// Matches the name, the scope, and the operation, source, and correlation fields.
    pub(super) fn matches(&self, template: &Template) -> bool {
        template.name == self.name.as_str()
            && matches!(template.scope, TemplateScope::Workspace { .. })
            && template
                .description
                .as_deref()
                .and_then(split_description)
                .is_some_and(|(operation, subject)| {
                    subject == self.subject
                        && self.operation.is_none_or(|expected| expected == operation)
                })
    }

    /// Uses the identity from a capture acknowledgment only at revision one.
    pub(super) fn captured(&self, template: &Template) -> Option<BackendSnapshot> {
        let TemplateScope::Workspace {
            revision: 1,
            status,
            ..
        } = template.scope
        else {
            return None;
        };
        if !self.matches(template) {
            return None;
        }
        let state = match status {
            TemplateStatus::Saving => SnapshotState::Creating,
            TemplateStatus::Ready => SnapshotState::Ready,
            TemplateStatus::Failed => SnapshotState::Failed,
        };
        Some(BackendSnapshot {
            provider_ref: self.name.provider_ref(),
            state,
        })
    }

    /// Confirms that the template read proves a single revision of this capture.
    pub(super) fn observed(&self, template: &Template) -> Option<BackendSnapshot> {
        if let TemplateScope::Workspace {
            revisions: Some(revisions),
            ..
        } = &template.scope
            && !matches!(revisions.as_slice(), [TemplateRevision { revision: 1 }])
        {
            return None;
        }
        self.captured(template)
    }
}

/// Splits a description into its canonical operation ID and the text that follows it.
///
/// A description without a leading canonical operation ID proves no capture.
fn split_description(description: &str) -> Option<(OperationId, &str)> {
    let (text, subject) = description
        .strip_prefix(OPERATION_PREFIX)?
        .split_once(' ')?;
    let operation: OperationId = text.parse().ok()?;
    (operation.to_string() == text).then_some((operation, subject))
}
