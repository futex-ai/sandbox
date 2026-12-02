//! Source validation and exact snapshot identity checks.

use sandbox_interface::{BackendSnapshot, Error, ProviderRef, Result, SnapshotState};

use crate::{
    config::canonical,
    control::{Template, TemplateRevision, TemplateScope, TemplateStatus},
    snapshot_name::SnapshotName,
    transport::InstanceId,
};

use super::Agent37SandboxBackend;

const CORRELATION_MAX_BYTES: usize = 256;

/// Identifies one snapshot capture without exposing its description in diagnostics.
pub(super) struct SnapshotIdentity {
    /// Exact instance used as the capture source.
    pub(super) source: InstanceId,
    /// Bare workspace template name.
    pub(super) name: SnapshotName,
    /// Exact source and correlation text stored on the template.
    pub(super) description: String,
}

impl Agent37SandboxBackend {
    /// Validates the source and correlation before constructing any provider request.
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
        let description = format!("source={} correlation={correlation}", source.as_str());
        Ok(SnapshotIdentity {
            source,
            name,
            description,
        })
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
            .and_then(|description| description.strip_prefix("source="))
            .and_then(|description| description.split_once(" correlation="))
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
    /// Matches the three inventory identity fields.
    pub(super) fn matches(&self, template: &Template) -> bool {
        template.name == self.name.as_str()
            && matches!(template.scope, TemplateScope::Workspace { .. })
            && template.description.as_deref() == Some(self.description.as_str())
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
