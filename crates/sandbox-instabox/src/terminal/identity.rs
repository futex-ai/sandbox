//! Canonical durable InstaBox terminal provider references.

use sandbox_interface::{Error, ProviderRef, Result, TerminalId};
use sandbox_runtime_assets::trusted_runtime::{
    manifest::TerminalSelector, terminal_record::TerminalIdentity,
};

const PROVIDER_PREFIX: &str = "instabox-pty-v1:";

pub(super) fn parse(reference: &ProviderRef) -> Result<TerminalIdentity> {
    let invalid = || Error::internal_message("invalid InstaBox terminal provider identity");
    let mut fields = reference
        .as_str()
        .strip_prefix(PROVIDER_PREFIX)
        .ok_or_else(invalid)?
        .split(':');
    match (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) {
        (Some(id), Some(pid), Some(start), Some(boot), None) => {
            let terminal_id = id
                .parse::<TerminalId>()
                .ok()
                .filter(|value| value.to_string() == id)
                .ok_or_else(invalid)?;
            let selector = TerminalSelector::parse(pid, start, boot).ok_or_else(invalid)?;
            Ok(TerminalIdentity {
                terminal_id,
                selector,
            })
        }
        _ => Err(invalid()),
    }
}

pub(super) fn encode(identity: &TerminalIdentity) -> ProviderRef {
    let selector = &identity.selector;
    ProviderRef::new(format!(
        "{PROVIDER_PREFIX}{}:{}:{}:{}",
        identity.terminal_id, selector.pid, selector.start, selector.boot_id,
    ))
}
