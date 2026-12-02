//! Access to complete process uploads captured by the local exec route.

use serde_json::Value;

use super::FakeServer;

impl FakeServer {
    /// Returns the manifests from completed uploads.
    pub(crate) fn manifests(&self) -> Vec<Value> {
        self.state
            .lock()
            .unwrap()
            .runtime
            .uploaded_bundles
            .iter()
            .map(|bundle| bundle["manifest"].clone())
            .collect()
    }

    /// Returns the completed uploads, including the staged helper sources.
    pub(crate) fn uploaded_bundles(&self) -> Vec<Value> {
        self.state.lock().unwrap().runtime.uploaded_bundles.clone()
    }
}
