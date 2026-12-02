//! Delay boundary for lifecycle polling.

use std::time::Duration;

use async_trait::async_trait;

/// Paces provider state reads during pause and resume.
#[async_trait]
pub trait Agent37Pacer: Send + Sync {
    /// Waits for the given duration before the next provider read.
    async fn wait(&self, duration: Duration);
}

/// Tokio-backed pacing for normal backend use.
pub(super) struct TokioPacer;

#[async_trait]
impl Agent37Pacer for TokioPacer {
    async fn wait(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}
