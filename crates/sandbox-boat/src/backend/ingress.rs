//! Boat private port ingress.

use sandbox_interface::{
    BackendPortIngressRequest, Error, PortIngress, PortIngressCredential, ResourceKind, Result,
    SandboxLifetime,
};
use tokio::time::Instant;
use url::Url;

use crate::{
    control::host::{BoatHostPortRequest, BoatHostPortResponse},
    error,
    transport::settings::BoatHttpSettings,
};

use super::{access_gate, configured::BoatSandboxBackend, identity, mapping};

pub(super) async fn resolve(
    backend: &BoatSandboxBackend,
    request: BackendPortIngressRequest,
) -> Result<PortIngress> {
    let BackendPortIngressRequest {
        sandbox_provider_ref,
        port,
    } = request;
    if matches!(port, 0 | 22 | 6080 | 8090 | 8911 | 47984..=48010) {
        return Err(Error::InvalidPort);
    }
    let backend_id = backend.config.backend_id();
    let unavailable = || Error::BackendUnavailable {
        backend_id: backend_id.to_owned(),
    };
    let deadline = Instant::now() + BoatHttpSettings::default().request_timeout;
    let sandbox = access_gate::open(
        backend.control.as_ref(),
        &backend.config,
        &sandbox_provider_ref,
        deadline,
        access_gate::ReservePolicy::Idle,
    )
    .await?
    .ok_or_else(unavailable)?;
    if sandbox.id != sandbox_provider_ref.as_str()
        || identity::lifetime(&sandbox.labels) != Some(SandboxLifetime::IdleAutoPause)
    {
        return Err(unavailable());
    }
    let subdomain = sandbox
        .subdomain
        .as_deref()
        .filter(|label| valid_subdomain(label))
        .ok_or_else(unavailable)?;
    let conventions = backend.config.runtime_conventions();
    let expected_host = format!("{subdomain}-{port}.{}", conventions.routing_domain());
    let upstream = match Url::parse(&format!("https://{expected_host}/")) {
        Ok(url) if confirms_origin(&url, &expected_host) && url.query().is_none() => url,
        _ => return Err(unavailable()),
    };

    let hosted = backend
        .control
        .host_port(
            sandbox_provider_ref.as_str(),
            BoatHostPortRequest {
                port,
                public: false,
                localhost: conventions.ingress_localhost(),
                title: None,
            },
        )
        .await;
    let hosted = match hosted {
        Err(error::Error::HostPortRefused) => return Err(Error::InvalidPort),
        Err(error::Error::Unauthorized) => {
            return Err(Error::AccessDenied {
                resource: ResourceKind::Sandbox,
            });
        }
        result => mapping::control_result(result, backend_id, Some(ResourceKind::Sandbox))?,
    };
    let credential = confirmed_credential(&hosted, port, &expected_host).ok_or_else(unavailable)?;
    Ok(PortIngress::new(upstream.to_string(), Some(credential)))
}

/// Checks Boat's subdomain format before the label becomes part of a host.
fn valid_subdomain(label: &str) -> bool {
    let alphanumeric = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let bytes = label.as_bytes();
    (3..=40).contains(&bytes.len())
        && alphanumeric(bytes[0])
        && alphanumeric(bytes[bytes.len() - 1])
        && !label.contains("--")
        && bytes.iter().all(|&byte| alphanumeric(byte) || byte == b'-')
}

fn confirms_origin(url: &Url, host: &str) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(host)
        && url.port().is_none()
        && url.path() == "/"
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}

fn confirmed_credential(
    hosted: &BoatHostPortResponse,
    port: u16,
    expected_host: &str,
) -> Option<PortIngressCredential> {
    if !hosted.confirms_private_port(port) {
        return None;
    }
    let url = Url::parse(&hosted.url).ok()?;
    if !confirms_origin(&url, expected_host) {
        return None;
    }
    let mut tokens = url
        .query_pairs()
        .filter_map(|(name, value)| (name == "_token").then_some(value));
    let token = tokens.next().filter(|value| !value.is_empty())?;
    if tokens.next().is_some() {
        return None;
    }
    PortIngressCredential::cookie("_port_auth", token.into_owned()).ok()
}
