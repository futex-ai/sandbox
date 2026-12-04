//! Private publication with exact identity, origin, and token checks.

use sandbox_interface::Result;
use tokio::time::Instant;

use crate::control::ports::{
    PortAccess, PortProtocol, PortPublication, valid_publication_id, valid_token,
};

use super::{InstaboxSandboxBackend, PortTarget, control_result, listing};

pub(super) struct PublishedToken {
    pub(super) publication: String,
    pub(super) token: String,
}

pub(super) async fn publish_or_rotate(
    backend: &InstaboxSandboxBackend,
    machine: &str,
    target: &PortTarget,
    fresh: Option<&PortPublication>,
    lease_end: Instant,
) -> Result<PublishedToken> {
    let rotate = listing::private_id(fresh).is_some();
    let reply = publish(backend, machine, target, lease_end, rotate).await?;
    let reply = if !rotate && reply.token.is_none() {
        publish(backend, machine, target, lease_end, true).await?
    } else {
        reply
    };
    let token = reply.token.ok_or_else(|| backend.runtime_unavailable())?;
    Ok(PublishedToken {
        publication: reply.id,
        token,
    })
}

async fn publish(
    backend: &InstaboxSandboxBackend,
    machine: &str,
    target: &PortTarget,
    lease_end: Instant,
    rotate: bool,
) -> Result<PortPublication> {
    if Instant::now() >= lease_end {
        return Err(backend.runtime_unavailable());
    }
    let reply = backend
        .control
        .publish_port(machine, target.port, rotate)
        .await;
    let reply = control_result(backend, reply)?;
    if reply.machine_id != machine
        || reply.port != target.port
        || reply.access != PortAccess::Private
        || reply.protocol == Some(PortProtocol::Tcp)
        || !valid_publication_id(&reply.id)
        || !target.confirms(&reply.url)
        || reply
            .token
            .as_deref()
            .is_some_and(|token| !valid_token(token))
    {
        return Err(backend.runtime_unavailable());
    }
    Ok(reply)
}
