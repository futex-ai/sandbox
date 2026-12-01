//! Validated InstaBox deployment settings for templates and runtime helpers.

use std::fmt;

use url::Host;

use crate::error::{Error, Result};

const CONVENTION_MAX_BYTES: usize = 255;
const PROCESS_NAME_MAX_BYTES: usize = 15;

/// Deployment settings for the control API and sandbox runtime.
#[derive(Clone, Eq, PartialEq)]
pub struct InstaboxRuntimeConventions {
    template_id: String,
    template_version: Option<String>,
    routing_domain: String,
    idle_timeout_seconds: u32,
    terminal_tag_prefix: String,
    screen_helper_path: String,
    image_helper_process_name: String,
    image_agent_process_name: String,
}

impl InstaboxRuntimeConventions {
    /// Selects the required sandbox template and sets neutral runtime defaults.
    pub fn new(template_id: impl Into<String>) -> Result<Self> {
        let template_id = template_id.into();
        if !valid_template_component(&template_id) {
            return Err(Error::InvalidRequest);
        }
        Ok(Self {
            template_id,
            template_version: None,
            routing_domain: "instabox.tech".to_owned(),
            idle_timeout_seconds: 1800,
            terminal_tag_prefix: "sandbox-terminal-".to_owned(),
            screen_helper_path: "/usr/local/bin/sandbox-screen".to_owned(),
            image_helper_process_name: "sandbox-helper".to_owned(),
            image_agent_process_name: "sandbox-agent".to_owned(),
        })
    }

    /// Selects a version of the configured sandbox template.
    pub fn with_template_version(mut self, version: impl Into<String>) -> Result<Self> {
        let version = version.into();
        if !valid_template_component(&version) {
            return Err(Error::InvalidRequest);
        }
        self.template_version = Some(version);
        Ok(self)
    }

    /// Sets the DNS suffix for private ports.
    pub fn with_routing_domain(mut self, domain: impl Into<String>) -> Result<Self> {
        let domain = domain.into();
        if !valid_routing_domain(&domain) {
            return Err(Error::InvalidRequest);
        }
        self.routing_domain = domain.to_ascii_lowercase();
        Ok(self)
    }

    /// Sets the idle suspend timeout from 300 to 1800 seconds in whole minutes.
    pub fn with_idle_timeout_seconds(mut self, seconds: u32) -> Result<Self> {
        if !(300..=1800).contains(&seconds) || !seconds.is_multiple_of(60) {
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

    /// Template selector sent as `templateId` in the API request.
    #[must_use]
    pub fn template_selector(&self) -> String {
        match &self.template_version {
            Some(version) => format!("{}@{version}", self.template_id),
            None => self.template_id.clone(),
        }
    }

    /// DNS suffix for private ports.
    #[must_use]
    pub fn routing_domain(&self) -> &str {
        &self.routing_domain
    }

    /// Idle suspend duration for a resumable sandbox.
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

impl fmt::Debug for InstaboxRuntimeConventions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InstaboxRuntimeConventions")
            .field("routing_domain", &self.routing_domain)
            .field("idle_timeout_seconds", &self.idle_timeout_seconds)
            .field("terminal_tag_prefix", &self.terminal_tag_prefix)
            .field("screen_helper_path", &"[redacted]")
            .field("image_helper_process_name", &self.image_helper_process_name)
            .field("image_agent_process_name", &self.image_agent_process_name)
            .finish_non_exhaustive()
    }
}

fn valid_template_component(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value.bytes().all(valid_name_byte)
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
        && !path.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn valid_process_name(name: &str) -> bool {
    (1..=PROCESS_NAME_MAX_BYTES).contains(&name.len())
        && !matches!(name, "." | "..")
        && name.bytes().all(valid_name_byte)
}

fn valid_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
}
