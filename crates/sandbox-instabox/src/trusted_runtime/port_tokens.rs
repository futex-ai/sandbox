//! Secret-safe exec requests and replies for the root port-token store.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_runtime_assets::trusted_runtime::image;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::time::timeout;
use uuid::Uuid;

use crate::{
    control::ports::{valid_publication_id, valid_token},
    error::Error,
    runtime::exec::ExecResult,
    transport::{
        runtime::{ExecCommand, InstaboxRuntimeTransport, MAX_EXEC_TIMEOUT, RuntimeRequest},
        runtime_route::RuntimeRoute,
    },
};

use super::layout;

const SOURCE: &str = include_str!("helpers/port_tokens.py");
const REPLY_LIMIT: usize = 64 * 1024;
// A release is one root Python exec. Allow 3 s for the exec + 2 s margin.
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);

/// Result of matching a listed publication against the saved record.
#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ClaimReply {
    /// A record for this publication contains the current token.
    Current {
        /// The private port credential.
        token: String,
    },
    /// Another call owns the active lease.
    Leased {},
    /// This call holds the lease and can reconcile the publication.
    Acquired {
        /// Identity in the stored record, or null for a missing record.
        #[serde(deserialize_with = "Deserialize::deserialize")]
        publication: Option<String>,
    },
}

/// Result of writing a credential under this call's lease.
#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum StoreReply {
    /// The helper saved the record and cleared this call's lease.
    Stored {},
    /// This call no longer owns the lease.
    Lost {},
}

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum ReleaseReply {
    Released {},
}

/// Failures at the adapter and trusted helper boundary.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TokenStoreError {
    /// The local exec request could not be built or validated.
    #[error("[sandbox_instabox/port_tokens] invalid helper request")]
    InvalidRequest,
    /// The provider did not deliver a complete normal helper exit.
    #[error("[sandbox_instabox/port_tokens] helper unavailable")]
    Unavailable,
    /// The helper reported a failure without revealing its output.
    #[error("[sandbox_instabox/port_tokens] helper exited with code {0}")]
    Exit(i32),
    /// The helper's stdout did not match the action's reply format.
    #[error("[sandbox_instabox/port_tokens] invalid helper reply")]
    InvalidReply,
}

#[derive(Serialize)]
struct Manifest<'a> {
    port: u16,
    owner: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    publication: Option<Option<&'a str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<&'a str>,
}

enum Action<'a> {
    Claim(Option<&'a str>),
    Store {
        publication: &'a str,
        token: &'a str,
    },
    Release,
}

/// One call's access to the private record of one machine port.
pub(crate) struct PortTokens<'a> {
    transport: &'a dyn InstaboxRuntimeTransport,
    machine: String,
    controller: String,
    port: u16,
    owner: String,
}

impl<'a> PortTokens<'a> {
    /// Uses a fresh lease owner for one ingress call.
    pub(crate) fn new(
        transport: &'a dyn InstaboxRuntimeTransport,
        machine: String,
        controller: String,
        port: u16,
    ) -> Self {
        Self {
            transport,
            machine,
            controller,
            port,
            owner: Uuid::new_v4().simple().to_string(),
        }
    }

    /// Returns the exact machine used by the helper and the control routes.
    pub(crate) fn machine(&self) -> &str {
        &self.machine
    }

    /// Reads the current token or attempts to acquire the lease.
    pub(crate) async fn claim(
        &self,
        publication: Option<&str>,
        remaining: Duration,
    ) -> Result<ClaimReply, TokenStoreError> {
        let reply = self.call(Action::Claim(publication), remaining).await?;
        match &reply {
            ClaimReply::Current { token } if !valid_token(token) => {
                Err(TokenStoreError::Unavailable)
            }
            ClaimReply::Acquired {
                publication: Some(id),
            } if !valid_publication_id(id) => Err(TokenStoreError::Unavailable),
            _ => Ok(reply),
        }
    }

    /// Saves the new token only while this call still owns the lease record.
    pub(crate) async fn store(
        &self,
        publication: &str,
        token: &str,
        remaining: Duration,
    ) -> Result<StoreReply, TokenStoreError> {
        self.call(Action::Store { publication, token }, remaining)
            .await
    }

    /// Best-effort release, with a budget separate from the ingress call.
    pub(crate) async fn release(&self) {
        let _ = timeout(
            CLEANUP_TIMEOUT,
            self.call::<ReleaseReply>(Action::Release, CLEANUP_TIMEOUT),
        )
        .await;
    }

    async fn call<T: DeserializeOwned>(
        &self,
        action: Action<'_>,
        remaining: Duration,
    ) -> Result<T, TokenStoreError> {
        let (action, publication, token) = match action {
            Action::Claim(publication) => ("claim", Some(publication), None),
            Action::Store { publication, token } => ("store", Some(Some(publication)), Some(token)),
            Action::Release => ("release", None, None),
        };
        let Ok(manifest) = serde_json::to_vec(&Manifest {
            port: self.port,
            owner: &self.owner,
            publication,
            token,
        }) else {
            return Err(TokenStoreError::InvalidRequest);
        };
        let source = image::root_command(
            SOURCE,
            "port_token_entry",
            &[action, &self.controller, layout::STATE],
        );
        let Ok(command) = ExecCommand::new(source, Some(STANDARD.encode(manifest))) else {
            return Err(TokenStoreError::InvalidRequest);
        };
        let request = RuntimeRequest {
            route: RuntimeRoute::Exec(self.machine.clone()),
            command,
            timeout: remaining.min(MAX_EXEC_TIMEOUT),
        };
        let bytes = match self.transport.exec(request, REPLY_LIMIT).await {
            Ok(bytes) => bytes,
            Err(Error::InvalidRequest) => return Err(TokenStoreError::InvalidRequest),
            Err(_) => return Err(TokenStoreError::Unavailable),
        };
        let Ok(output) = ExecResult::decode(&bytes) else {
            return Err(TokenStoreError::Unavailable);
        };
        let Some(stdout) = output.normal_stdout() else {
            return Err(TokenStoreError::Unavailable);
        };
        if output.exit_code != 0 {
            return Err(TokenStoreError::Exit(output.exit_code));
        }
        match serde_json::from_str(stdout) {
            Ok(reply) => Ok(reply),
            Err(_) => Err(TokenStoreError::InvalidReply),
        }
    }
}
