//! Validated deployment settings for lifetime and runtime access.

use std::fmt;

use url::Host;

use crate::{
    error::{Error, Result},
    profile::valid_template_name,
};

pub(crate) const MIN_IDLE_SECONDS: u32 = 300;
pub(crate) const MAX_IDLE_SECONDS: u32 = 86_400;
const MAX_CONVENTION_BYTES: usize = 255;
const SNAPSHOT_DIGEST_HEX_LEN: usize = 32;

/// Deployment values shared by all Agent37 profiles.
#[derive(Clone, Eq, PartialEq)]
pub struct Agent37RuntimeConventions {
    routing_domain: String,
    metadata_key_prefix: String,
    snapshot_name_prefix: String,
    idle_timeout_seconds: u32,
    ingress_link_lifetime_seconds: u32,
    controller_account: String,
    workload_account: String,
    terminal_tag_prefix: String,
    screen_helper_path: String,
    image_helper_process_name: String,
    image_agent_process_name: String,
}

impl Default for Agent37RuntimeConventions {
    fn default() -> Self {
        Self {
            routing_domain: "agent37.app".to_owned(),
            metadata_key_prefix: "sandbox".to_owned(),
            snapshot_name_prefix: "sandbox-snapshot-".to_owned(),
            idle_timeout_seconds: 900,
            ingress_link_lifetime_seconds: 3600,
            controller_account: "node".to_owned(),
            workload_account: "sandbox-workload".to_owned(),
            terminal_tag_prefix: "sandbox-terminal-".to_owned(),
            screen_helper_path: "/usr/local/bin/sandbox-screen".to_owned(),
            image_helper_process_name: "sandbox-helper".to_owned(),
            image_agent_process_name: "sandbox-agent".to_owned(),
        }
    }
}

impl Agent37RuntimeConventions {
    /// Sets the DNS suffix used for embed links.
    pub fn with_routing_domain(mut self, domain: impl Into<String>) -> Result<Self> {
        let domain = domain.into();
        if !valid_domain(&domain) {
            return Err(invalid("routing_domain"));
        }
        self.routing_domain = domain;
        Ok(self)
    }

    /// Sets the key prefix for deployment metadata.
    pub fn with_metadata_key_prefix(mut self, prefix: impl Into<String>) -> Result<Self> {
        let prefix = prefix.into();
        if !valid_prefixed_name(&prefix, b'_', 63) {
            return Err(invalid("metadata_key_prefix"));
        }
        self.metadata_key_prefix = prefix;
        Ok(self)
    }

    /// Sets the prefix of digest-named workspace snapshots.
    pub fn with_snapshot_name_prefix(mut self, prefix: impl Into<String>) -> Result<Self> {
        let prefix = prefix.into();
        if prefix.is_empty()
            || prefix.len() > 63 - SNAPSHOT_DIGEST_HEX_LEN
            || !valid_template_name(&format!("{prefix}0"))
        {
            return Err(invalid("snapshot_name_prefix"));
        }
        self.snapshot_name_prefix = prefix;
        Ok(self)
    }

    /// Sets the idle timeout in seconds, from 300 to 86400.
    pub fn with_idle_timeout_seconds(mut self, seconds: u32) -> Result<Self> {
        if !(MIN_IDLE_SECONDS..=MAX_IDLE_SECONDS).contains(&seconds) {
            return Err(invalid("idle_timeout_seconds"));
        }
        self.idle_timeout_seconds = seconds;
        Ok(self)
    }

    /// Sets the embed link lifetime in seconds, from 60 to 604800.
    pub fn with_ingress_link_lifetime_seconds(mut self, seconds: u32) -> Result<Self> {
        if !(60..=604_800).contains(&seconds) {
            return Err(invalid("ingress_link_lifetime_seconds"));
        }
        self.ingress_link_lifetime_seconds = seconds;
        Ok(self)
    }

    /// Sets distinct non-root controller and workload accounts.
    pub fn with_accounts(
        mut self,
        controller: impl Into<String>,
        workload: impl Into<String>,
    ) -> Result<Self> {
        let controller = controller.into();
        let workload = workload.into();
        if controller == workload || !valid_account(&controller) || !valid_account(&workload) {
            return Err(invalid("accounts"));
        }
        self.controller_account = controller;
        self.workload_account = workload;
        Ok(self)
    }

    /// Sets the tag prefix used to identify terminal processes.
    pub fn with_terminal_tag_prefix(mut self, prefix: impl Into<String>) -> Result<Self> {
        let prefix = prefix.into();
        if prefix.len() > MAX_CONVENTION_BYTES
            || !prefix.ends_with('-')
            || !prefix.bytes().all(valid_name_byte)
        {
            return Err(invalid("terminal_tag_prefix"));
        }
        self.terminal_tag_prefix = prefix;
        Ok(self)
    }

    /// Sets the absolute path of the screen helper installed by the template.
    pub fn with_screen_helper_path(mut self, path: impl Into<String>) -> Result<Self> {
        let path = path.into();
        if path.len() > MAX_CONVENTION_BYTES
            || !path.strip_prefix('/').is_some_and(|relative| {
                relative
                    .split('/')
                    .all(|part| !matches!(part, "" | "." | ".."))
            })
            || path
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err(invalid("screen_helper_path"));
        }
        self.screen_helper_path = path;
        Ok(self)
    }

    /// Sets the exact process names used in image cleanup.
    pub fn with_image_process_names(
        mut self,
        helper: impl Into<String>,
        agent: impl Into<String>,
    ) -> Result<Self> {
        let helper = helper.into();
        let agent = agent.into();
        if !valid_process_name(&helper) || !valid_process_name(&agent) {
            return Err(invalid("image_process_names"));
        }
        self.image_helper_process_name = helper;
        self.image_agent_process_name = agent;
        Ok(self)
    }

    /// DNS suffix used for embed links.
    #[must_use]
    pub fn routing_domain(&self) -> &str {
        &self.routing_domain
    }

    /// Prefix used for adapter metadata keys.
    #[must_use]
    pub fn metadata_key_prefix(&self) -> &str {
        &self.metadata_key_prefix
    }

    /// Prefix used for saved-snapshot template names.
    #[must_use]
    pub fn snapshot_name_prefix(&self) -> &str {
        &self.snapshot_name_prefix
    }

    /// Idle timeout in seconds for an idle-auto-pause instance.
    #[must_use]
    pub fn idle_timeout_seconds(&self) -> u32 {
        self.idle_timeout_seconds
    }

    /// Embed link lifetime in seconds.
    #[must_use]
    pub fn ingress_link_lifetime_seconds(&self) -> u32 {
        self.ingress_link_lifetime_seconds
    }

    /// Non-root default template user that owns private upload staging.
    #[must_use]
    pub fn controller_account(&self) -> &str {
        &self.controller_account
    }

    /// Restricted account for caller work.
    #[must_use]
    pub fn workload_account(&self) -> &str {
        &self.workload_account
    }

    /// Prefix used for terminal process tags.
    #[must_use]
    pub fn terminal_tag_prefix(&self) -> &str {
        &self.terminal_tag_prefix
    }

    /// Absolute path of the screen helper.
    #[must_use]
    pub fn screen_helper_path(&self) -> &str {
        &self.screen_helper_path
    }

    /// Helper and agent process names used in image cleanup.
    #[must_use]
    pub fn image_process_names(&self) -> (&str, &str) {
        (
            &self.image_helper_process_name,
            &self.image_agent_process_name,
        )
    }
}

impl fmt::Debug for Agent37RuntimeConventions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Agent37RuntimeConventions")
            .field("idle_timeout_seconds", &self.idle_timeout_seconds)
            .field(
                "ingress_link_lifetime_seconds",
                &self.ingress_link_lifetime_seconds,
            )
            .field("screen_helper_path", &"[redacted]")
            .finish_non_exhaustive()
    }
}

fn invalid(field: &'static str) -> Error {
    Error::InvalidConvention { field }
}

fn valid_prefixed_name(name: &str, punctuation: u8, maximum: usize) -> bool {
    (1..=maximum).contains(&name.len())
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == punctuation)
}

fn valid_account(name: &str) -> bool {
    name != "root"
        && name.len() <= 31
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

fn valid_domain(domain: &str) -> bool {
    domain.len() <= 253
        && matches!(Host::parse(domain), Ok(Host::Domain(_)))
        && domain.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label.as_bytes()[0].is_ascii_alphanumeric()
                && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn valid_process_name(name: &str) -> bool {
    (1..=15).contains(&name.len())
        && !matches!(name, "." | "..")
        && name.bytes().all(valid_name_byte)
}

fn valid_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
}
