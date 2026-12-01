//! Independent screen stack conformance probe.

use uuid::Uuid;

use crate::{
    BackendEnsureScreenStackRequest, BackendResizeScreenStackRequest, Error, ProviderRef,
    ResourceOwner, Result, SandboxLifecycle, SandboxLifetime, SandboxScreens, ScreenStackOutcome,
    ScreenViewportSize,
    conformance::sandbox_request,
    conformance_resources::{ConformanceResources, TokioRecoverySleeper, finish},
};

/// Creates a sandbox, ensures its screen stack twice, and applies one viewport.
///
/// The caller selects a screen-capable profile or snapshot and a supported
/// lifetime. The probe destroys its sandbox after success or failure.
pub async fn exercise_screens(
    lifecycle: &dyn SandboxLifecycle,
    screens: &dyn SandboxScreens,
    profile: &str,
    lifetime: SandboxLifetime,
    snapshot_provider_ref: Option<ProviderRef>,
) -> Result<()> {
    let sleeper = TokioRecoverySleeper;
    let mut resources = ConformanceResources::new(&sleeper);
    let outcome = async {
        let owner = ResourceOwner::agent(Uuid::now_v7(), Uuid::now_v7());
        let request = sandbox_request(owner, profile, snapshot_provider_ref, lifetime);
        let sandbox = resources.create_sandbox(lifecycle, request).await?;
        let ensure = BackendEnsureScreenStackRequest {
            sandbox_provider_ref: sandbox.provider_ref.clone(),
        };
        let first = screens.ensure_screen_stack(ensure.clone()).await?;
        let second = screens.ensure_screen_stack(ensure).await?;
        if !matches!(first, ScreenStackOutcome::Ready { .. }) || second != first {
            return Err(Error::internal_message(
                "backend screen stack did not remain ready with the same capabilities",
            ));
        }

        let viewport = ScreenViewportSize::new(1280, 800)?;
        let applied = screens
            .resize_screen_stack(BackendResizeScreenStackRequest {
                sandbox_provider_ref: sandbox.provider_ref,
                viewport,
                deadline_at: None,
            })
            .await?;
        if applied != viewport {
            return Err(Error::internal_message(
                "backend screen resize returned a different viewport",
            ));
        }
        Ok(())
    }
    .await;
    finish(outcome, resources.cleanup().await)
}
