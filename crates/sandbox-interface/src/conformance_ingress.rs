//! Independent port ingress conformance probe.

use uuid::Uuid;

use crate::{
    BackendPortIngressRequest, Error, ResourceOwner, Result, SandboxLifecycle, SandboxLifetime,
    SandboxPortIngress,
    conformance::sandbox_request,
    conformance_resources::{ConformanceResources, TokioRecoverySleeper, finish},
};

/// Creates and recovers a sandbox, then resolves its port 4173.
///
/// The caller selects a lifetime that the provider supports for ingress.
/// The probe destroys its sandbox after either success or failure.
pub async fn exercise_port_ingress(
    lifecycle: &dyn SandboxLifecycle,
    ingress: &dyn SandboxPortIngress,
    profile: &str,
    lifetime: SandboxLifetime,
) -> Result<()> {
    let sleeper = TokioRecoverySleeper;
    let mut resources = ConformanceResources::new(&sleeper);
    let outcome = async {
        let owner = ResourceOwner::agent(Uuid::now_v7(), Uuid::now_v7());
        let sandbox = resources
            .create_sandbox(lifecycle, sandbox_request(owner, profile, None, lifetime))
            .await?;
        let ingress = ingress
            .port_ingress(BackendPortIngressRequest {
                sandbox_provider_ref: sandbox.provider_ref,
                port: 4173,
            })
            .await?;
        if ingress.upstream_url().is_empty() {
            return Err(Error::internal_message(
                "backend port ingress returned an empty upstream URL",
            ));
        }
        Ok(())
    }
    .await;
    finish(outcome, resources.cleanup().await)
}
