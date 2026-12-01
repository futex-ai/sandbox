//! Bounded readiness polling on a recovered sandbox.

use std::time::Duration;

use tokio::time::timeout;

use crate::{
    BackendCreateSandboxRequest, BackendSandbox, Error, Result, SandboxLifecycle, SandboxState,
};

use super::ledger::{ConformanceResources, RecoverySleeper};

const READINESS_TIMEOUT: Duration = Duration::from_secs(60);
const READINESS_INTERVAL: Duration = Duration::from_secs(1);
const READINESS_POLLS: usize = 60;

impl<'a> ConformanceResources<'a> {
    /// Creates and tracks the recovered sandbox before waiting for it to accept work.
    pub(crate) async fn create_sandbox(
        &mut self,
        lifecycle: &'a dyn SandboxLifecycle,
        request: BackendCreateSandboxRequest,
    ) -> Result<BackendSandbox> {
        let recovered = self.create_sandbox_without_wait(lifecycle, request).await?;
        let sandbox = if recovered.state == SandboxState::Creating {
            let readiness = inspect_until_settled(lifecycle, self.sleeper, recovered);
            match timeout(READINESS_TIMEOUT, readiness).await {
                Ok(result) => result?,
                Err(_) => {
                    return Err(Error::SandboxStateConflict {
                        state: SandboxState::Creating,
                    });
                }
            }
        } else {
            recovered
        };
        if sandbox.state != SandboxState::Ready {
            return Err(Error::SandboxStateConflict {
                state: sandbox.state,
            });
        }
        Ok(sandbox)
    }
}

async fn inspect_until_settled(
    lifecycle: &dyn SandboxLifecycle,
    sleeper: &dyn RecoverySleeper,
    mut sandbox: BackendSandbox,
) -> Result<BackendSandbox> {
    let id = sandbox.provider_ref.clone();
    for _ in 0..READINESS_POLLS {
        sleeper.sleep(READINESS_INTERVAL).await;
        sandbox = lifecycle.inspect_sandbox(id.clone()).await?;
        if sandbox.provider_ref != id {
            return Err(Error::internal_message(
                "backend sandbox readiness check changed provider identity",
            ));
        }
        if sandbox.state != SandboxState::Creating {
            break;
        }
    }
    Ok(sandbox)
}
