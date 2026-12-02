//! Saved template recovery and deletion scoped to this test's random prefix.

use std::{io, time::Duration};

use sandbox_interface::ProviderRef;
use tokio::time::{sleep, timeout};

use super::support::{LiveCase, LiveResult, LiveStage};

const RECOVERY_BUDGET: Duration = Duration::from_secs(90);

/// The saved template that this test might need to remove.
pub(super) enum SnapshotCleanup {
    /// No capture started.
    Unused,
    /// Capture may have started. The provider reference is unknown.
    Pending,
    /// A capture returned the exact template name.
    Known(String),
    /// The shared probe already deleted the template it created.
    Deleted,
}

impl LiveCase {
    /// Verifies the test namespace is empty and records the upcoming capture.
    pub(super) async fn track_snapshot_attempt(&mut self) -> LiveResult<()> {
        if self.snapshot_name().await?.is_some() {
            return Err(io::Error::other("live snapshot prefix is already in use"));
        }
        self.snapshot = SnapshotCleanup::Pending;
        Ok(())
    }

    /// Records the bare template name only after checking the revision pin and namespace.
    pub(super) fn track_snapshot(&mut self, reference: &ProviderRef) -> LiveResult<String> {
        let name = reference
            .as_str()
            .strip_suffix("@1")
            .filter(|name| self.owns_template_name(name))
            .ok_or_else(|| io::Error::other("expected a live snapshot pinned to revision 1"))?
            .to_owned();
        self.snapshot = SnapshotCleanup::Known(name.clone());
        Ok(name)
    }

    /// Deletes owned templates even if the adapter refused their description or revision.
    pub(super) async fn cleanup_snapshots(&self) -> LiveResult<()> {
        let name = match &self.snapshot {
            SnapshotCleanup::Unused => return Ok(()),
            SnapshotCleanup::Pending => self.find_pending_template().await?,
            SnapshotCleanup::Known(name) => name.clone(),
            SnapshotCleanup::Deleted => {
                let Some(name) = self.snapshot_name().await? else {
                    return Ok(());
                };
                self.delete_and_confirm(&name).await?;
                return Err(io::Error::other(
                    "the snapshot probe left a template after deletion",
                ));
            }
        };
        self.delete_and_confirm(&name).await
    }

    async fn delete_and_confirm(&self, name: &str) -> LiveResult<()> {
        self.control.delete_template(name).await?;
        if self.control.template(name).await?.is_some() {
            return Err(io::Error::other("live template remains after cleanup"));
        }
        Ok(())
    }

    async fn find_pending_template(&self) -> LiveResult<String> {
        timeout(RECOVERY_BUDGET, async {
            loop {
                if let Some(name) = self.snapshot_name().await? {
                    return Ok(name);
                }
                sleep(Duration::from_secs(2)).await;
            }
        })
        .await
        .stage("find an unacknowledged capture under the live template prefix")?
    }

    async fn snapshot_name(&self) -> LiveResult<Option<String>> {
        let templates = self.control.templates().await?;
        let mut names = templates
            .iter()
            .filter(|template| template["scope"].as_str() == Some("workspace"))
            .filter_map(|template| template["name"].as_str())
            .filter(|name| self.owns_template_name(name));
        let name = names.next();
        if names.next().is_some() {
            return Err(io::Error::other(
                "multiple templates match the live snapshot prefix",
            ));
        }
        Ok(name.map(str::to_owned))
    }

    fn owns_template_name(&self, name: &str) -> bool {
        name.strip_prefix(self.conventions.snapshot_name_prefix())
            .is_some_and(|suffix| {
                suffix.len() == 32
                    && suffix
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            })
    }
}
