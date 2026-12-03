//! Bounded exec envelopes and machine-readable provider refusals.

use std::num::NonZeroU32;

use reqwest::StatusCode;
use sandbox_interface::{BillingRefusalReason, SandboxStartRefusal};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    control::refusal::{self, Code},
    error::{Error, Result},
};

use super::{Plane, Response};

pub(crate) const MAX_COMMAND_BYTES: usize = 96 * 1024;
const MAX_BODY_BYTES: usize = 1_000_000;
const MAX_REPLY_STREAM: usize = 512_000;

#[derive(Clone, Copy)]
pub(crate) enum ExecUser {
    Root,
    Controller,
}

#[derive(Serialize)]
struct ExecRequest<'a> {
    name: String,
    command: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    user: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<bool>,
}

#[derive(Deserialize)]
pub(crate) struct HelperOutput {
    pub(crate) exit_code: i32,
    pub(crate) stdout: String,
    stderr: String,
    truncated: bool,
}

impl HelperOutput {
    pub(crate) fn no_diagnostics(&self) -> bool {
        self.stderr.is_empty()
    }

    pub(crate) fn empty_success(&self) -> bool {
        self.exit_code == 0 && self.stdout.is_empty() && self.no_diagnostics()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Background {
    #[serde(rename = "pid")]
    _pid: NonZeroU32,
}

#[derive(PartialEq, Eq)]
pub(super) enum Retry {
    NotStarted,
    WakeFailed,
    InvalidRequest,
    Ambiguous,
}

pub(super) fn foreground(body: &[u8]) -> Result<HelperOutput> {
    match serde_json::from_slice::<HelperOutput>(body) {
        Ok(output) if output.truncated => Err(Error::TruncatedExecReply),
        Ok(output)
            if output.stdout.len() < MAX_REPLY_STREAM && output.stderr.len() < MAX_REPLY_STREAM =>
        {
            Ok(output)
        }
        _ => Err(Error::InvalidExecReply),
    }
}

pub(super) fn background(body: &[u8]) -> Result<()> {
    match serde_json::from_slice::<Background>(body) {
        Ok(_) => Ok(()),
        Err(_) => Err(Error::InvalidExecReply),
    }
}

pub(super) fn encode(command: &str, user: ExecUser, background: bool) -> Result<Vec<u8>> {
    if command.is_empty() || command.len() > MAX_COMMAND_BYTES || command.contains('\0') {
        return Err(Error::InvalidRequest);
    }
    let request = ExecRequest {
        name: Uuid::new_v4().simple().to_string(),
        command,
        user: matches!(user, ExecUser::Root).then_some("root"),
        background: background.then_some(true),
    };
    match serde_json::to_vec(&request) {
        Ok(bytes) if bytes.len() <= MAX_BODY_BYTES => Ok(bytes),
        _ => Err(Error::InvalidRequest),
    }
}

pub(super) fn classify(response: &Response) -> Result<Retry> {
    match (response.status, refusal::code(Plane::Exec, &response.body)) {
        (StatusCode::SERVICE_UNAVAILABLE, Some(Code::TryAgain)) => Ok(Retry::NotStarted),
        (StatusCode::SERVICE_UNAVAILABLE, Some(Code::WakeTimeout | Code::WakeFailed)) => {
            Ok(Retry::WakeFailed)
        }
        (StatusCode::GATEWAY_TIMEOUT, Some(Code::TryAgain)) => Ok(Retry::Ambiguous),
        (StatusCode::BAD_REQUEST, Some(Code::InvalidRequest)) => Ok(Retry::InvalidRequest),
        (StatusCode::PAYMENT_REQUIRED, Some(Code::InstanceSuspended)) => Err(Error::StartRefused {
            refusal: SandboxStartRefusal::Billing {
                reason: BillingRefusalReason::BillingRequired,
            },
        }),
        (StatusCode::NOT_FOUND, _) => Err(Error::NotFound),
        (StatusCode::UNAUTHORIZED, Some(Code::InvalidApiKey))
        | (StatusCode::FORBIDDEN, Some(Code::IpNotAllowed)) => Err(Error::Unauthorized),
        _ => Err(Error::Unavailable),
    }
}
