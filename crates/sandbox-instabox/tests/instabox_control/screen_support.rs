//! Screen requests and fixture data for the production HTTPS backend.

use std::{fmt::Debug, sync::Arc, time::SystemTime};

use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    control::client::ReqwestInstaboxControlApi,
};
use sandbox_interface::{
    BackendEnsureScreenStackRequest, BackendResizeScreenStackRequest, Error, ProviderRef, Result,
    SandboxScreens, ScreenStackCapabilities, ScreenStackOutcome, ScreenViewportSize,
};

use super::support::{
    clock::fixture_clock,
    fixture::{Fixture, profile},
    screen_replies::ScreenReply,
    state::{MACHINE_ID, provider_error},
    wire::Reply,
};

const BACKEND_ID: &str = "fixture-backend";
pub(super) const HELPER: &str = "/opt/screen/test'helper;$fixture";
pub(super) const CAPABILITIES: &[u8] = br#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#;
pub(super) const ACK: &[u8] = br#"{"version":1,"width":1280,"height":800}"#;
pub(super) const PRIVATE_STDOUT: &str = "fixture-secret-stdout";
pub(super) const PRIVATE_STDERR: &str = "fixture-secret-stderr";
/// Exec suffix for the detached runner start.
pub(super) const SUPERVISE: &str = " supervise detached";
/// Exec suffix for permission to start the workload.
pub(super) const RELEASE: &str = " release";

pub(super) struct ScreenFixture {
    pub(super) api: Fixture,
    pub(super) backend: InstaboxSandboxBackend,
}

impl ScreenFixture {
    pub(super) async fn start() -> Self {
        let api = Fixture::start().await;
        let conventions = InstaboxRuntimeConventions::new("fixture-template")
            .unwrap()
            .with_screen_helper_path(HELPER)
            .unwrap();
        let config = InstaboxAdapterConfig::new(
            BACKEND_ID,
            "fixture-key",
            [("general".to_owned(), profile())].into(),
            conventions,
        )
        .unwrap()
        .with_api_origin(&api.origin)
        .unwrap();
        let transport = Arc::new(api.transport(Default::default()));
        let control = Arc::new(ReqwestInstaboxControlApi::with_transport(transport.clone()));
        let backend = InstaboxSandboxBackend::with_runtime_transport(config, control, transport)
            .with_clock(fixture_clock());
        api.runtime(|runtime| runtime.screen.helper = Some(HELPER));
        Self { api, backend }
    }

    pub(super) async fn ensure(&self) -> Result<ScreenStackOutcome> {
        self.backend
            .ensure_screen_stack(BackendEnsureScreenStackRequest {
                sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
            })
            .await
    }

    pub(super) async fn resize(&self, deadline: Option<SystemTime>) -> Result<ScreenViewportSize> {
        self.backend
            .resize_screen_stack(BackendResizeScreenStackRequest {
                sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
                viewport: viewport(),
                deadline_at: deadline.map(Into::into),
            })
            .await
    }
}

pub(super) fn viewport() -> ScreenViewportSize {
    ScreenViewportSize::new(1280, 800).unwrap()
}

/// Builds an exec refusal for a full provider pool.
pub(super) fn quota() -> Reply {
    provider_error(429, "quota_exceeded", true, None, None)
}

pub(super) fn ready(dynamic_resize: bool) -> ScreenStackOutcome {
    ScreenStackOutcome::Ready {
        capabilities: ScreenStackCapabilities { dynamic_resize },
    }
}

pub(super) fn with_stdout(stdout: &[u8]) -> ScreenReply {
    ScreenReply {
        stdout: stdout.to_vec(),
        ..Default::default()
    }
}

pub(super) fn oversized_stdout(prefix: &[u8]) -> Vec<u8> {
    let mut output = prefix.to_vec();
    output.resize(4097, b' ');
    output
}

pub(super) fn oversized_stderr() -> Vec<u8> {
    let mut output = PRIVATE_STDERR.as_bytes().to_vec();
    output.resize(64 * 1024 + 1, b' ');
    output
}

pub(super) fn assert_unavailable<T: Debug>(result: Result<T>, case: &str) {
    assert!(
        matches!(&result, Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID),
        "{case}: {result:?}"
    );
    assert_redacted(&result.unwrap_err());
}

pub(super) fn assert_unconfirmed(result: Result<ScreenViewportSize>, case: &str) {
    assert!(
        matches!(result, Err(Error::ScreenViewportResizeUnconfirmed)),
        "{case}: {result:?}"
    );
    assert_redacted(&result.unwrap_err());
}

fn assert_redacted(error: &Error) {
    for message in [error.to_string(), format!("{error:?}")] {
        for secret in [HELPER, "/usr/bin/python3", PRIVATE_STDOUT, PRIVATE_STDERR] {
            assert!(!message.contains(secret), "screen error exposed {secret}");
        }
    }
}
