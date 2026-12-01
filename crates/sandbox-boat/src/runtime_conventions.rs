//! Validated routing, timeout, helper, and process settings.

use std::fmt;

use url::Host;

use crate::error::{Error, Result};

const CONVENTION_MAX_BYTES: usize = 255;
const PROCESS_NAME_MAX_BYTES: usize = 15;

/// Boat's maximum auto-stop timeout in seconds.
pub(crate) const MAX_TTL_SECONDS: u32 = 2_592_000;

/// Deployment values used to reach and manage Boat sandbox workloads.
#[derive(Clone, Eq, PartialEq)]
pub struct BoatRuntimeConventions {
    routing_domain: String,
    ingress_localhost: bool,
    idle_timeout_seconds: u32,
    terminal_tag_prefix: String,
    screen_helper_path: String,
    image_helper_process_name: String,
    image_agent_process_name: String,
}

impl Default for BoatRuntimeConventions {
    fn default() -> Self {
        Self {
            routing_domain: "on.boat.dev".to_owned(),
            ingress_localhost: false,
            idle_timeout_seconds: 900,
            terminal_tag_prefix: "sandbox-terminal-".to_owned(),
            screen_helper_path: "/usr/local/bin/sandbox-screen".to_owned(),
            image_helper_process_name: "sandbox-helper".to_owned(),
            image_agent_process_name: "sandbox-agent".to_owned(),
        }
    }
}

impl fmt::Debug for BoatRuntimeConventions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoatRuntimeConventions")
            .field("routing_domain", &self.routing_domain)
            .field("ingress_localhost", &self.ingress_localhost)
            .field("idle_timeout_seconds", &self.idle_timeout_seconds)
            .field("terminal_tag_prefix", &self.terminal_tag_prefix)
            .field("screen_helper_path", &"[redacted]")
            .field("image_helper_process_name", &self.image_helper_process_name)
            .field("image_agent_process_name", &self.image_agent_process_name)
            .finish()
    }
}

impl BoatRuntimeConventions {
    /// Sets the DNS suffix for provider-hosted ports.
    pub fn with_routing_domain(mut self, domain: impl Into<String>) -> Result<Self> {
        let domain = domain.into();
        if !valid_routing_domain(&domain) {
            return Err(Error::InvalidRequest);
        }
        self.routing_domain = domain.to_ascii_lowercase();
        Ok(self)
    }

    /// Sets whether Boat relays to a service bound to loopback.
    #[must_use]
    pub fn with_ingress_localhost(mut self, localhost: bool) -> Self {
        self.ingress_localhost = localhost;
        self
    }

    /// Sets the auto-stop duration, from 1 second to 30 days.
    pub fn with_idle_timeout_seconds(mut self, seconds: u32) -> Result<Self> {
        if !valid_ttl_seconds(seconds) {
            return Err(Error::InvalidRequest);
        }
        self.idle_timeout_seconds = seconds;
        Ok(self)
    }

    /// Sets the prefix used to identify terminal processes.
    pub fn with_terminal_tag_prefix(mut self, prefix: impl Into<String>) -> Result<Self> {
        let prefix = prefix.into();
        if prefix.len() > CONVENTION_MAX_BYTES
            || !prefix.ends_with('-')
            || !prefix.bytes().all(valid_name_byte)
        {
            return Err(Error::InvalidRequest);
        }
        self.terminal_tag_prefix = prefix;
        Ok(self)
    }

    /// Sets the absolute executable path installed by screen templates.
    pub fn with_screen_helper_path(mut self, path: impl Into<String>) -> Result<Self> {
        let path = path.into();
        if !valid_screen_helper_path(&path) {
            return Err(Error::InvalidRequest);
        }
        self.screen_helper_path = path;
        Ok(self)
    }

    /// Sets the exact helper and agent process names used in image cleanup.
    pub fn with_image_process_names(
        mut self,
        helper: impl Into<String>,
        agent: impl Into<String>,
    ) -> Result<Self> {
        let helper = helper.into();
        let agent = agent.into();
        if !valid_process_name(&helper) || !valid_process_name(&agent) {
            return Err(Error::InvalidRequest);
        }
        self.image_helper_process_name = helper;
        self.image_agent_process_name = agent;
        Ok(self)
    }

    /// DNS suffix for provider-hosted ports.
    #[must_use]
    pub fn routing_domain(&self) -> &str {
        &self.routing_domain
    }

    /// Whether Boat should relay to services bound to loopback.
    #[must_use]
    pub fn ingress_localhost(&self) -> bool {
        self.ingress_localhost
    }

    /// Auto-stop duration for a resumable sandbox.
    #[must_use]
    pub fn idle_timeout_seconds(&self) -> u32 {
        self.idle_timeout_seconds
    }

    /// Prefix used to identify terminal processes.
    #[must_use]
    pub fn terminal_tag_prefix(&self) -> &str {
        &self.terminal_tag_prefix
    }

    /// Absolute executable path installed by screen templates.
    #[must_use]
    pub fn screen_helper_path(&self) -> &str {
        &self.screen_helper_path
    }

    /// Exact helper process name used in image cleanup.
    #[must_use]
    pub fn image_helper_process_name(&self) -> &str {
        &self.image_helper_process_name
    }

    /// Exact agent process name used in image cleanup.
    #[must_use]
    pub fn image_agent_process_name(&self) -> &str {
        &self.image_agent_process_name
    }
}

pub(crate) fn valid_ttl_seconds(seconds: u32) -> bool {
    (1..=MAX_TTL_SECONDS).contains(&seconds)
}

fn valid_routing_domain(domain: &str) -> bool {
    domain.len() <= 253
        && domain.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label.as_bytes()[0].is_ascii_alphanumeric()
                && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
        && matches!(Host::parse(domain), Ok(Host::Domain(_)))
}

fn valid_screen_helper_path(path: &str) -> bool {
    path.len() <= CONVENTION_MAX_BYTES
        && path.strip_prefix('/').is_some_and(|relative| {
            relative
                .split('/')
                .all(|part| !matches!(part, "" | "." | ".."))
        })
        && !path
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
}

fn valid_process_name(name: &str) -> bool {
    (1..=PROCESS_NAME_MAX_BYTES).contains(&name.len())
        && !matches!(name, "." | "..")
        && name.bytes().all(valid_name_byte)
}

fn valid_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
}

#[cfg(test)]
#[path = "_tests_/runtime_conventions_tests.rs"]
mod runtime_conventions_tests;
