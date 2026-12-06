//! Validated InstaBox origin, credentials, and deployment profiles.

use std::{collections::BTreeMap, fmt};

use sandbox_interface::{SANDBOX_PROFILE_MAX_ITEMS, valid_sandbox_profile_name};
use url::Url;

use crate::{
    error::{Error, Result},
    runtime_conventions::InstaboxRuntimeConventions,
    size::InstaboxSize,
};

const DEFAULT_API_ORIGIN: &str = "https://api.instabox.sh";

/// Deployment-owned size and egress requirements for a profile.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstaboxProfile {
    /// Size used when a create request selects no explicit size.
    pub size: InstaboxSize,
    /// Whether the profile permits open public egress.
    pub allow_public_egress: bool,
    /// Deployment deny rules. InstaBox requires an empty list.
    pub denied_destinations: Vec<String>,
}

/// Validated account configuration. The API key stays outside the workload.
#[derive(Clone, Eq, PartialEq)]
pub struct InstaboxAdapterConfig {
    backend_id: String,
    api_origin: String,
    api_key: String,
    profiles: BTreeMap<String, InstaboxProfile>,
    conventions: InstaboxRuntimeConventions,
}

impl InstaboxAdapterConfig {
    /// Validates the account configuration and selects the default HTTPS origin.
    pub fn new(
        backend_id: impl Into<String>,
        api_key: impl Into<String>,
        profiles: BTreeMap<String, InstaboxProfile>,
        conventions: InstaboxRuntimeConventions,
    ) -> Result<Self> {
        let backend_id = backend_id.into();
        let api_key = api_key.into();
        if !canonical(&backend_id)
            || backend_id.len() > 256
            || !valid_header_token(&api_key)
            || profiles.is_empty()
            || profiles.len() > SANDBOX_PROFILE_MAX_ITEMS
            || profiles.iter().any(|(name, profile)| {
                !valid_sandbox_profile_name(name)
                    || !profile.allow_public_egress
                    || !profile.denied_destinations.is_empty()
            })
        {
            return Err(Error::InvalidRequest);
        }
        Ok(Self {
            backend_id,
            api_origin: DEFAULT_API_ORIGIN.to_owned(),
            api_key,
            profiles,
            conventions,
        })
    }

    /// Selects a validated HTTPS origin with an optional port.
    pub fn with_api_origin(mut self, origin: impl AsRef<str>) -> Result<Self> {
        self.api_origin = normalize_origin(origin.as_ref())?;
        Ok(self)
    }

    /// Exact API origin without a trailing slash.
    #[must_use]
    pub fn api_origin(&self) -> &str {
        &self.api_origin
    }

    /// Stable backend identity used by the consumer registry.
    #[must_use]
    pub fn backend_id(&self) -> &str {
        &self.backend_id
    }

    /// Profile with the exact configured name, if present.
    #[must_use]
    pub fn profile(&self, name: &str) -> Option<&InstaboxProfile> {
        self.profiles.get(name)
    }

    /// Validated deployment conventions.
    #[must_use]
    pub fn runtime_conventions(&self) -> &InstaboxRuntimeConventions {
        &self.conventions
    }

    pub(crate) fn api_key(&self) -> &str {
        &self.api_key
    }
}

impl fmt::Debug for InstaboxAdapterConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InstaboxAdapterConfig")
            .field("api_origin", &self.api_origin)
            .field("api_key", &"[redacted]")
            .field("profile_count", &self.profiles.len())
            .field("conventions", &self.conventions)
            .finish_non_exhaustive()
    }
}

/// Rejects text with padding or no content, as required for backend IDs.
pub(crate) fn canonical(value: &str) -> bool {
    !value.is_empty() && value.trim() == value
}

/// Accepts nonempty visible ASCII for credentials and idempotency keys.
pub(crate) fn valid_header_token(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

/// Validates the written authority before URL parsing can normalize a path.
fn normalize_origin(origin: &str) -> Result<String> {
    let Some((scheme, authority)) = origin.split_once("://") else {
        return Err(Error::InvalidRequest);
    };
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    if !scheme.eq_ignore_ascii_case("https")
        || authority.is_empty()
        || authority.ends_with(':')
        || authority.contains(['/', '\\', '@', '?', '#'])
        || authority
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(Error::InvalidRequest);
    }
    match Url::parse(origin) {
        Ok(url) if url.has_host() => Ok(url.origin().ascii_serialization()),
        _ => Err(Error::InvalidRequest),
    }
}
