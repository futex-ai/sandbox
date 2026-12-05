//! Reconciles one port against the provider's latest inventory.

use sandbox_interface::{Error, Result};

use crate::control::ports::{PortAccess, PortProtocol, PortPublication, valid_publication_id};

use super::{InstaboxSandboxBackend, PortTarget, control_result};

pub(super) async fn checked(
    backend: &InstaboxSandboxBackend,
    machine: &str,
    target: &PortTarget,
) -> Result<Option<PortPublication>> {
    let inventory = control_result(backend, backend.control.list_ports(machine).await)?;
    if !inventory.enabled {
        return Err(backend.runtime_unavailable());
    }
    let mut matching = inventory
        .ports
        .into_iter()
        .filter(|entry| entry.port == target.port);
    let Some(entry) = matching.next() else {
        return Ok(None);
    };
    if matching.next().is_some() {
        return Err(backend.runtime_unavailable());
    }
    if entry.protocol == Some(PortProtocol::Tcp) {
        return Err(Error::InvalidPort);
    }
    if entry.machine_id != machine
        || !valid_publication_id(&entry.id)
        || !target.confirms(&entry.url)
    {
        return Err(backend.runtime_unavailable());
    }
    Ok(Some(entry))
}

pub(super) fn private_id(entry: Option<&PortPublication>) -> Option<&str> {
    entry
        .filter(|entry| entry.access == PortAccess::Private)
        .map(|entry| entry.id.as_str())
}
