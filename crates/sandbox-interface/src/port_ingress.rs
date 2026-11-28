//! Call-local provider-neutral HTTP port-ingress contract.

use std::fmt;

use crate::{ProviderRef, ResourceOwner, SandboxId};

/// Provider request to resolve one sandbox port into an authenticated upstream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackendPortIngressRequest {
    /// Source provider sandbox reference.
    pub sandbox_provider_ref: ProviderRef,
    /// Exact HTTP port inside the sandbox.
    pub port: u16,
}

/// Authorized request to resolve one owned sandbox port.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PortIngressRequest {
    /// Caller resource owner.
    pub owner: ResourceOwner,
    /// Stable sandbox handle.
    pub sandbox_id: SandboxId,
    /// Exact HTTP port inside the sandbox.
    pub port: u16,
}

/// How a consumer sends a port-ingress credential to the upstream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PortIngressCredentialKind {
    /// Send the credential as its own HTTP header.
    Header,
    /// Merge the credential with the cookies forwarded to the upstream.
    Cookie,
}

/// A port-ingress credential cannot be sent as one header or cookie.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum PortIngressCredentialError {
    /// The name is empty or contains characters outside the HTTP token grammar.
    #[error("[sandbox_interface/port_ingress] invalid credential name")]
    InvalidName,
    /// The Cookie header requires a typed cookie credential.
    #[error("[sandbox_interface/port_ingress] Cookie header requires a cookie credential")]
    CookieHeader,
    /// The value contains characters that are invalid for the credential kind.
    #[error("[sandbox_interface/port_ingress] invalid credential value")]
    InvalidValue,
}

/// Call-local header or cookie credential required by a sandbox upstream.
#[derive(Clone, Eq, PartialEq)]
pub struct PortIngressCredential {
    kind: PortIngressCredentialKind,
    name: String,
    value: String,
}

impl PortIngressCredential {
    /// Creates one credential for an HTTP header other than Cookie.
    pub fn header(
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<Self, PortIngressCredentialError> {
        let name = name.into();
        if !valid_credential_name(&name) {
            return Err(PortIngressCredentialError::InvalidName);
        }
        if name.eq_ignore_ascii_case("cookie") {
            return Err(PortIngressCredentialError::CookieHeader);
        }
        let value = value.into();
        if value
            .bytes()
            .any(|byte| byte.is_ascii_control() && byte != b'\t')
        {
            return Err(PortIngressCredentialError::InvalidValue);
        }
        Ok(Self {
            kind: PortIngressCredentialKind::Header,
            name,
            value,
        })
    }

    /// Creates one credential to merge with the forwarded cookies.
    pub fn cookie(
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<Self, PortIngressCredentialError> {
        let name = name.into();
        if !valid_credential_name(&name) {
            return Err(PortIngressCredentialError::InvalidName);
        }
        let value = value.into();
        if !valid_cookie_value(&value) {
            return Err(PortIngressCredentialError::InvalidValue);
        }
        Ok(Self {
            kind: PortIngressCredentialKind::Cookie,
            name,
            value,
        })
    }

    /// Returns how to send the credential to the upstream.
    #[must_use]
    pub const fn kind(&self) -> PortIngressCredentialKind {
        self.kind
    }

    /// Borrows the provider-defined header or cookie name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Borrows the secret credential value for the immediate upstream request.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Returns the Cookie header value for the immediate upstream request.
    ///
    /// Pass an empty string when there are no forwarded cookies. This keeps other
    /// cookies in order and replaces all case-sensitive matches of the credential
    /// name with one credential cookie. Returns `None` for a header credential.
    #[must_use]
    pub fn merge_cookie_header(&self, existing: &str) -> Option<String> {
        if self.kind != PortIngressCredentialKind::Cookie {
            return None;
        }

        let mut merged = String::new();
        for pair in existing.split(';') {
            let pair = pair.trim_matches([' ', '\t']);
            if pair.is_empty()
                || pair
                    .split_once('=')
                    .is_some_and(|(name, _)| name.trim_end_matches([' ', '\t']) == self.name)
            {
                continue;
            }
            merged.push_str(pair);
            merged.push_str("; ");
        }
        merged.push_str(&self.name);
        merged.push('=');
        merged.push_str(&self.value);
        Some(merged)
    }
}

/// HTTP header and cookie names both use the HTTP token grammar.
fn valid_credential_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

/// A cookie value uses RFC 6265 cookie octets and may have surrounding quotes.
fn valid_cookie_value(value: &str) -> bool {
    let body = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);
    body.bytes()
        .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b',' | b';' | b'\\'))
}

impl fmt::Debug for PortIngressCredential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PortIngressCredential")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("value", &"[redacted]")
            .finish()
    }
}

/// Call-local upstream for one exact sandbox port.
#[derive(Clone, Eq, PartialEq)]
pub struct PortIngress {
    upstream_url: String,
    credential: Option<PortIngressCredential>,
}

impl PortIngress {
    /// Creates an upstream that must remain inside trusted runtime composition.
    #[must_use]
    pub fn new(upstream_url: impl Into<String>, credential: Option<PortIngressCredential>) -> Self {
        Self {
            upstream_url: upstream_url.into(),
            credential,
        }
    }

    /// Borrows the exact provider upstream URL.
    #[must_use]
    pub fn upstream_url(&self) -> &str {
        &self.upstream_url
    }

    /// Borrows the optional immediate-request transport credential.
    #[must_use]
    pub const fn credential(&self) -> Option<&PortIngressCredential> {
        self.credential.as_ref()
    }
}

impl fmt::Debug for PortIngress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PortIngress")
            .field("upstream_url", &"[redacted]")
            .field("credential", &self.credential)
            .finish()
    }
}

#[cfg(test)]
#[path = "_tests_/port_ingress_tests.rs"]
mod port_ingress_tests;
