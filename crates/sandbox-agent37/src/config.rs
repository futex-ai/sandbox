//! Immutable exact origins, workspace key, and deployment profiles.

use std::{collections::BTreeMap, fmt};

use sandbox_interface::{SANDBOX_PROFILE_MAX_ITEMS, valid_sandbox_profile_name};
use url::Url;

use crate::{
    error::{Error, Result},
    profile::Agent37Profile,
    runtime_conventions::Agent37RuntimeConventions,
};

const CONTROL_ORIGIN: &str = "https://api.agent37.com";
const EXEC_ORIGIN: &str = "https://sandbox.agent37.app";
const MAX_CREATE_TIMEOUT_SECONDS: u32 = 1800;

/// Validated Agent37 deployment configuration.
#[derive(Clone)]
pub struct Agent37AdapterConfig {
    backend_id: String,
    control_origin: Url,
    exec_origin: Url,
    api_key: String,
    profiles: BTreeMap<String, Agent37Profile>,
    conventions: Agent37RuntimeConventions,
    create_timeout_seconds: u32,
}

impl Agent37AdapterConfig {
    /// Uses the production origins and a 900-second create request timeout.
    pub fn new(
        backend_id: impl Into<String>,
        api_key: impl Into<String>,
        profiles: BTreeMap<String, Agent37Profile>,
    ) -> Result<Self> {
        let backend_id = backend_id.into();
        let api_key = api_key.into();
        if !canonical(&backend_id) || backend_id.len() > 256 {
            return Err(Error::InvalidBackendId);
        }
        if !(1..=4096).contains(&api_key.len())
            || !api_key.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
        {
            return Err(Error::InvalidApiKey);
        }
        if !(1..=SANDBOX_PROFILE_MAX_ITEMS).contains(&profiles.len())
            || !profiles.keys().all(|name| valid_sandbox_profile_name(name))
        {
            return Err(Error::InvalidProfiles);
        }
        Ok(Self {
            backend_id,
            control_origin: parse_origin(CONTROL_ORIGIN)?,
            exec_origin: parse_origin(EXEC_ORIGIN)?,
            api_key,
            profiles,
            conventions: Agent37RuntimeConventions::default(),
            create_timeout_seconds: 900,
        })
    }

    /// Sets both exact HTTPS origins, with no user information, path, query, or fragment.
    pub fn with_origins(mut self, control: &str, exec: &str) -> Result<Self> {
        self.control_origin = parse_origin(control)?;
        self.exec_origin = parse_origin(exec)?;
        Ok(self)
    }

    /// Sets the absolute create request timeout in seconds, from 1 to 1800.
    pub fn with_create_timeout_seconds(mut self, seconds: u32) -> Result<Self> {
        if !(1..=MAX_CREATE_TIMEOUT_SECONDS).contains(&seconds) {
            return Err(Error::InvalidCreateTimeout);
        }
        self.create_timeout_seconds = seconds;
        Ok(self)
    }

    /// Sets the deployment conventions after they pass validation.
    #[must_use]
    pub fn with_runtime_conventions(mut self, conventions: Agent37RuntimeConventions) -> Self {
        self.conventions = conventions;
        self
    }

    /// Stable ID for the consumer registry.
    #[must_use]
    pub fn backend_id(&self) -> &str {
        &self.backend_id
    }

    /// Exact HTTPS control origin, before the fixed version prefix.
    #[must_use]
    pub fn control_origin(&self) -> &Url {
        &self.control_origin
    }

    /// Exact HTTPS exec origin, before the fixed version prefix.
    #[must_use]
    pub fn exec_origin(&self) -> &Url {
        &self.exec_origin
    }

    /// Absolute create request timeout in seconds.
    #[must_use]
    pub fn create_timeout_seconds(&self) -> u32 {
        self.create_timeout_seconds
    }

    /// Deployment conventions shared by the adapter's capabilities.
    #[must_use]
    pub fn runtime_conventions(&self) -> &Agent37RuntimeConventions {
        &self.conventions
    }

    /// Returns whether a logical profile is configured on this backend.
    #[must_use]
    pub fn has_profile(&self, name: &str) -> bool {
        self.profile(name).is_some()
    }

    pub(crate) fn profile(&self, name: &str) -> Option<&Agent37Profile> {
        self.profiles.get(name)
    }

    pub(crate) fn api_key(&self) -> &str {
        &self.api_key
    }
}

impl fmt::Debug for Agent37AdapterConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Agent37AdapterConfig")
            .field("control_origin", &self.control_origin.origin())
            .field("exec_origin", &self.exec_origin.origin())
            .field("api_key", &"[redacted]")
            .field("profile_count", &self.profiles.len())
            .field("create_timeout_seconds", &self.create_timeout_seconds)
            .field("conventions", &self.conventions)
            .finish_non_exhaustive()
    }
}

pub(crate) fn canonical(value: &str) -> bool {
    !value.is_empty() && value.trim() == value && !value.chars().any(char::is_control)
}

fn parse_origin(value: &str) -> Result<Url> {
    let Some((scheme, authority)) = value.split_once("://") else {
        return Err(Error::InvalidOrigin);
    };
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    if !scheme.eq_ignore_ascii_case("https")
        || authority.is_empty()
        || authority.bytes().any(|byte| {
            byte.is_ascii_control()
                || byte.is_ascii_whitespace()
                || matches!(byte, b'@' | b'/' | b'\\' | b'?' | b'#' | b'%')
        })
    {
        return Err(Error::InvalidOrigin);
    }
    match Url::parse(value) {
        Ok(url) if url.has_host() && url.scheme() == "https" && url.path() == "/" => Ok(url),
        _ => Err(Error::InvalidOrigin),
    }
}

#[cfg(test)]
#[path = "_tests_/config_tests.rs"]
mod config_tests;
