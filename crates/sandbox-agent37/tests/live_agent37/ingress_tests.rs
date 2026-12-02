//! Live proof that a signed embed host names the requested instance and port.

use async_trait::async_trait;
use sandbox_interface::{
    BackendPortIngressRequest, Error, PortIngress, Result, SandboxLifetime, SandboxPortIngress,
    exercise_port_ingress,
};
use url::Url;

use super::support::{LiveCase, LiveProfile, LiveStage, PROFILE, run_live};

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_ingress_returns_a_port_bound_embed_host() {
    run_live(LiveProfile::General, async |case: &mut LiveCase| {
        exercise_port_ingress(case, case, PROFILE, SandboxLifetime::IdleAutoPause)
            .await
            .stage("resolve and validate an Agent37 embed link")
    })
    .await;
}

#[async_trait]
impl SandboxPortIngress for LiveCase {
    async fn port_ingress(&self, request: BackendPortIngressRequest) -> Result<PortIngress> {
        let prefix = format!(
            "{}-{}-",
            request.sandbox_provider_ref.as_str(),
            request.port
        );
        let suffix = format!(".{}", self.conventions.routing_domain());
        let ingress = self.backend.port_ingress(request).await?;
        let url = Url::parse(ingress.upstream_url())
            .map_err(|_| Error::internal_message("invalid live embed URL"))?;
        let valid_host = url
            .host_str()
            .and_then(|host| host.strip_prefix(&prefix))
            .and_then(|host| host.strip_suffix(&suffix))
            .is_some_and(|token| {
                token.len() == 40
                    && token
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            });
        if !valid_host
            || url.scheme() != "https"
            || url.port().is_some()
            || url.path() != "/"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || ingress.credential().is_some()
        {
            return Err(Error::internal_message(
                "expected the exact Agent37 HTTPS embed host with no additional credential",
            ));
        }
        Ok(ingress)
    }
}
