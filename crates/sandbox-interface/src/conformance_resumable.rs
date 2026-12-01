//! Independent resumable lifecycle conformance.

use std::time::Duration;

use uuid::Uuid;

use crate::{
    BackendSandbox, Error, ProviderRef, ResourceOwner, Result, SandboxLifecycle, SandboxLifetime,
    SandboxResumableLifecycle, SandboxState,
    conformance::sandbox_request,
    conformance_resources::{ConformanceResources, TokioRecoverySleeper, finish},
};

#[cfg(test)]
#[path = "_tests_/conformance_resumable_tests.rs"]
mod conformance_resumable_tests;

/// Proves pause and resume alongside read-only one-shot verification.
/// Owns both sandboxes and attempts cleanup even after a transition fails.
pub async fn exercise_resumable_lifecycle(
    lifecycle: &dyn SandboxLifecycle,
    resumable: &dyn SandboxResumableLifecycle,
    profile: &str,
) -> Result<()> {
    let sleeper = TokioRecoverySleeper;
    let mut resources = ConformanceResources::new(&sleeper);
    let owner = ResourceOwner::agent(Uuid::now_v7(), Uuid::now_v7());
    let outcome = async {
        let idle = resources
            .create_sandbox(
                lifecycle,
                sandbox_request(owner, profile, None, SandboxLifetime::IdleAutoPause),
            )
            .await?;
        let id = idle.provider_ref;
        let paused = resumable.pause_sandbox(id.clone()).await?;
        require_transition(lifecycle, &paused, &id, SandboxState::Paused).await?;
        let resumed = resumable.resume_sandbox(id.clone()).await?;
        require_transition(lifecycle, &resumed, &id, SandboxState::Ready).await?;

        let one_shot = resources
            .create_sandbox(
                lifecycle,
                sandbox_request(
                    owner,
                    profile,
                    None,
                    SandboxLifetime::OneShot {
                        max_lifetime: Duration::from_secs(60),
                    },
                ),
            )
            .await?;
        let id = one_shot.provider_ref;
        let verified = resumable.resume_sandbox(id.clone()).await?;
        require_state(&verified, &id, SandboxState::Ready)?;
        match resumable.pause_sandbox(id.clone()).await {
            Err(Error::BackendUnavailable { .. } | Error::SandboxStateConflict { .. }) => {}
            Err(error) => return Err(error),
            Ok(_) => {
                return Err(Error::internal_message(
                    "backend allowed pausing a one-shot sandbox",
                ));
            }
        }
        let inspected = lifecycle.inspect_sandbox(id.clone()).await?;
        require_state(&inspected, &id, SandboxState::Ready)
    }
    .await;
    let cleanup = resources.cleanup().await;
    finish(outcome, cleanup)
}

/// Verifies the transition reply and a separate inspection against the same state and identity.
pub(crate) async fn require_transition(
    lifecycle: &dyn SandboxLifecycle,
    reply: &BackendSandbox,
    id: &ProviderRef,
    expected: SandboxState,
) -> Result<()> {
    require_state(reply, id, expected)?;
    let inspected = lifecycle.inspect_sandbox(id.clone()).await?;
    require_state(&inspected, id, expected)
}

fn require_state(sandbox: &BackendSandbox, id: &ProviderRef, expected: SandboxState) -> Result<()> {
    require_identity(sandbox, id)?;
    if sandbox.state != expected {
        return Err(Error::SandboxStateConflict {
            state: sandbox.state,
        });
    }
    Ok(())
}

fn require_identity(sandbox: &BackendSandbox, id: &ProviderRef) -> Result<()> {
    if sandbox.provider_ref != *id {
        return Err(Error::internal_message(
            "resumable probe changed sandbox identity",
        ));
    }
    Ok(())
}
