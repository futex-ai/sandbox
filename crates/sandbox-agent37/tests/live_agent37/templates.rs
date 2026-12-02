//! Saved template recovery and deletion scoped to this test's random prefix.

use std::{io, time::Duration};

use sandbox_interface::ProviderRef;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use super::support::{LiveCase, LiveResult, LiveStage};

const RECOVERY_BUDGET: Duration = Duration::from_secs(90);
const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// The saved templates that this test might need to remove.
pub(super) enum SnapshotCleanup {
    /// No capture started.
    Unused,
    /// Capture may have started. The provider reference is unknown.
    Pending,
    /// A capture returned the exact template name.
    Known(String),
    /// The complete harness may have started more than one capture.
    ConformancePending,
    /// The shared probe deleted the templates it created.
    Deleted,
}

impl LiveCase {
    /// Verifies the test namespace is empty and records the upcoming capture.
    pub(super) async fn track_snapshot_attempt(&mut self) -> LiveResult<()> {
        self.require_unused_snapshot_prefix().await?;
        self.snapshot = SnapshotCleanup::Pending;
        Ok(())
    }

    /// Reserves the test namespace for all captures in the complete harness.
    pub(super) async fn track_conformance_snapshots(&mut self) -> LiveResult<()> {
        self.require_unused_snapshot_prefix().await?;
        self.snapshot = SnapshotCleanup::ConformancePending;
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
            SnapshotCleanup::ConformancePending => {
                return self.cleanup_conformance_snapshots().await;
            }
            SnapshotCleanup::Deleted => {
                if self.delete_owned_templates().await? {
                    return Err(io::Error::other(
                        "the snapshot probe left a template after deletion",
                    ));
                }
                return Ok(());
            }
        };
        self.delete_and_confirm(&name).await
    }

    async fn require_unused_snapshot_prefix(&self) -> LiveResult<()> {
        if !self.snapshot_names().await?.is_empty() {
            return Err(io::Error::other("live snapshot prefix is already in use"));
        }
        Ok(())
    }

    /// Covers late saves after a timeout even if another template was already visible.
    async fn cleanup_conformance_snapshots(&self) -> LiveResult<()> {
        let deadline = Instant::now() + RECOVERY_BUDGET;
        let mut cleanup = Ok(());
        loop {
            cleanup = cleanup.and(self.delete_owned_templates().await.map(|_| ()));
            let now = Instant::now();
            if now >= deadline {
                return cleanup;
            }
            sleep_until((now + POLL_INTERVAL).min(deadline)).await;
        }
    }

    async fn delete_owned_templates(&self) -> LiveResult<bool> {
        let names = self.snapshot_names().await?;
        let mut cleanup = Ok(());
        for name in &names {
            cleanup = cleanup.and(self.delete_and_confirm(name).await);
        }
        cleanup.map(|()| !names.is_empty())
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
                let mut names = self.snapshot_names().await?;
                if names.len() > 1 {
                    return Err(io::Error::other(
                        "multiple templates match the live snapshot prefix",
                    ));
                }
                if let Some(name) = names.pop() {
                    return Ok(name);
                }
                sleep(POLL_INTERVAL).await;
            }
        })
        .await
        .stage("find an unacknowledged capture under the live template prefix")?
    }

    async fn snapshot_names(&self) -> LiveResult<Vec<String>> {
        let templates = self.control.templates().await?;
        Ok(templates
            .iter()
            .filter(|template| template["scope"].as_str() == Some("workspace"))
            .filter_map(|template| template["name"].as_str())
            .filter(|name| self.owns_template_name(name))
            .map(str::to_owned)
            .collect())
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
