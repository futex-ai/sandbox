//! Sandbox access, timing, and diagnostics for trusted root helper calls.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use async_trait::async_trait;
use futures_util::poll;
use sandbox_interface::{Error, ProviderRef, Result, SandboxLifetime, SandboxState};
use serde_json::json;
use tokio::{sync::Notify, time};
use unimock::{Clause, MockFn, Unimock, matching};

use crate::{
    BoatAdapterConfig, BoatProfile, BoatRuntimeConventions,
    control::{
        api::{BoatControlApi, BoatControlApiMock},
        client::ReqwestBoatControlApi,
        types::{BoatSandbox, LIFETIME_LABEL, TTL_LABEL},
    },
    error,
    transport::{
        http::{BoatHttpResponse, BoatHttpTransport, BoatHttpTransportMock},
        request::BoatHttpRequest,
        runtime::{
            BoatByteStream, BoatRuntimeRequest, BoatRuntimeTransport, BoatRuntimeTransportMock,
        },
    },
};

use super::{
    api::{BoatRuntimeApiMock, HelperOutput},
    client::HttpsBoatRuntimeApi,
    configured::{BoatRuntime, BoatTrustedRuntime, TrustedHelperCommand},
    control_support::mock_origin,
};

const BACKEND_ID: &str = "boat";
const SANDBOX_ID: &str = "bx_abcdefgh";
const COMMAND: &str = "trusted helper fixture";
const IDLE_TTL: u32 = 5;
const TIMEOUT: Duration = Duration::from_secs(10);
const ONE_SHOT: SandboxLifetime = SandboxLifetime::OneShot {
    max_lifetime: Duration::from_secs(60),
};

#[tokio::test(start_paused = true)]
async fn runs_helper_on_exact_one_shot_sandbox_without_refresh() {
    let runtime = mocked_runtime((
        BoatControlApiMock::get_sandbox
            .next_call(matching!((id) if *id == SANDBOX_ID))
            .returns(Ok(sandbox("ready", ONE_SHOT))),
        BoatRuntimeApiMock::helper
            .next_call(matching!((id, command, _) if *id == SANDBOX_ID && command == COMMAND))
            .returns(Ok(HelperOutput {
                exit_code: Some(7),
                stdout: "helper acknowledgment".to_owned(),
                normal: false,
            })),
    ));

    let output = run(&runtime, TIMEOUT).await.unwrap();

    assert_eq!(output.exit_code, Some(7));
    assert_eq!(output.stdout, "helper acknowledgment");
    assert!(!output.normal);
}

#[tokio::test(start_paused = true)]
async fn refreshes_idle_auto_pause_before_running_helper() {
    for (timeout, expected_ttl) in [
        (Duration::from_secs(2), IDLE_TTL),
        (TIMEOUT, 10),
        (Duration::from_millis(10_001), 11),
    ] {
        let ready = sandbox("ready", SandboxLifetime::IdleAutoPause);
        let runtime = mocked_runtime((
            BoatControlApiMock::get_sandbox
                .next_call(matching!((id) if *id == SANDBOX_ID))
                .returns(Ok(ready.clone())),
            BoatControlApiMock::update_sandbox
                .next_call(matching!((id, _) if *id == SANDBOX_ID))
                .answers_arc(Arc::new(move |_, _, request| {
                    assert_eq!(request.ttl_seconds, expected_ttl);
                    Ok(ready.clone())
                })),
            BoatRuntimeApiMock::helper
                .next_call(matching!((id, _, _) if *id == SANDBOX_ID))
                .returns(Ok(HelperOutput {
                    exit_code: Some(1),
                    stdout: String::new(),
                    normal: true,
                })),
        ));

        assert_eq!(run(&runtime, timeout).await.unwrap().exit_code, Some(1));
    }
}

#[tokio::test(start_paused = true)]
async fn refuses_stopped_sandbox_before_running_helper() {
    let runtime = mocked_runtime(
        BoatControlApiMock::get_sandbox
            .some_call(matching!((id) if *id == SANDBOX_ID))
            .returns(Ok(sandbox("archived", SandboxLifetime::IdleAutoPause))),
    );

    assert!(matches!(
        run(&runtime, TIMEOUT).await,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Paused
        })
    ));
}

#[tokio::test(start_paused = true)]
async fn rejects_zero_or_overflowing_budget_before_access() {
    let runtime = mocked_runtime(());

    for timeout in [Duration::ZERO, Duration::MAX] {
        assert_unavailable(run(&runtime, timeout).await);
    }
}

#[tokio::test(start_paused = true)]
async fn expires_during_access_without_running_helper() {
    let resume = Arc::new(Notify::new());
    let runtime = BoatTrustedRuntime::new(
        config(),
        held_read(resume.clone()),
        Arc::new(Unimock::new(())),
    );
    let call = run(&runtime, TIMEOUT);
    tokio::pin!(call);

    assert!(
        poll!(call.as_mut()).is_pending(),
        "the gate must wait for the read"
    );
    time::advance(TIMEOUT).await;
    resume.notify_one();

    assert_unavailable(call.await);
}

#[tokio::test(start_paused = true)]
async fn uses_remaining_helper_budget_and_expires_at_original_deadline() {
    let resume = Arc::new(Notify::new());
    let transport = HeldTransport {
        resume: Arc::new(Notify::new()),
        inner: Unimock::new(
            BoatRuntimeTransportMock::request
                .some_call(matching!((request) if request.timeout == Duration::from_secs(7)))
                .returns(Err(error::Error::Unavailable)),
        ),
    };
    let api = HttpsBoatRuntimeApi::new(Arc::new(transport));
    let runtime = BoatTrustedRuntime::new(config(), held_read(resume.clone()), Arc::new(api));
    let call = run(&runtime, TIMEOUT);
    tokio::pin!(call);

    assert!(
        poll!(call.as_mut()).is_pending(),
        "the gate must wait for the read"
    );
    time::advance(Duration::from_secs(3)).await;
    resume.notify_one();
    assert!(
        poll!(call.as_mut()).is_pending(),
        "the helper must reach the transport"
    );
    time::advance(Duration::from_secs(6)).await;
    assert!(
        poll!(call.as_mut()).is_pending(),
        "the helper still has time left"
    );
    time::advance(Duration::from_secs(1)).await;

    let result = time::timeout(Duration::from_millis(1), call)
        .await
        .expect("the helper must stop waiting at its deadline");
    assert_unavailable(result);
}

#[tokio::test(start_paused = true)]
async fn maps_helper_transport_errors_and_hides_command_diagnostics() {
    let runtime = mocked_runtime((
        BoatControlApiMock::get_sandbox
            .next_call(matching!((id) if *id == SANDBOX_ID))
            .returns(Ok(sandbox("ready", ONE_SHOT))),
        BoatRuntimeApiMock::helper
            .next_call(matching!((id, command, _) if *id == SANDBOX_ID && command == COMMAND))
            .returns(Err(error::Error::internal_message(COMMAND))),
    ));
    let command = TrustedHelperCommand::new(COMMAND.to_owned());

    assert!(!format!("{command:?}").contains(COMMAND));
    let result = runtime
        .trusted_helper(&ProviderRef::new(SANDBOX_ID), command, TIMEOUT)
        .await;
    let error = result.err().expect("expected a helper error");
    assert!(!format!("{error:?} {error}").contains(COMMAND));
    assert_unavailable(Err(error));
}

async fn run(runtime: &dyn BoatRuntime, timeout: Duration) -> Result<HelperOutput> {
    runtime
        .trusted_helper(
            &ProviderRef::new(SANDBOX_ID),
            TrustedHelperCommand::new(COMMAND.to_owned()),
            timeout,
        )
        .await
}

fn assert_unavailable(result: Result<HelperOutput>) {
    assert!(
        matches!(result, Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID)
    );
}

fn mocked_runtime(setup: impl Clause) -> BoatTrustedRuntime {
    let provider = Arc::new(Unimock::new(setup));
    BoatTrustedRuntime::new(config(), provider.clone(), provider)
}

fn config() -> BoatAdapterConfig {
    let profile = BoatProfile {
        provider_size: "default".to_owned(),
        allow_public_egress: true,
        denied_destinations: Vec::new(),
    };
    let conventions = BoatRuntimeConventions::default()
        .with_idle_timeout_seconds(IDLE_TTL)
        .unwrap();
    BoatAdapterConfig::new(
        BACKEND_ID,
        mock_origin(),
        "placeholder",
        BTreeMap::from([("general".to_owned(), profile)]),
    )
    .unwrap()
    .with_runtime_conventions(conventions)
}

fn sandbox(state: &str, lifetime: SandboxLifetime) -> BoatSandbox {
    let ttl_seconds = lifetime.one_shot_timeout_seconds().unwrap();
    let mut row = json!({
        "id": SANDBOX_ID,
        "state": state,
        "snapshots": ttl_seconds.is_none(),
        "labels": { (LIFETIME_LABEL): lifetime.metadata_kind() },
    });
    if let Some(seconds) = ttl_seconds {
        row["labels"][TTL_LABEL] = json!(seconds.to_string());
    }
    serde_json::from_value(row).unwrap()
}

fn held_read(resume: Arc<Notify>) -> Arc<dyn BoatControlApi> {
    let reply = json!({"ok": true, "type": "sandbox.info", "sandbox": {"id": SANDBOX_ID, "state": "ready"}});
    let transport = HeldTransport {
        resume,
        inner: Unimock::new(
            BoatHttpTransportMock::send
                .some_call(matching!(_))
                .returns(Ok(BoatHttpResponse {
                    status: 200,
                    body: reply.to_string().into_bytes(),
                    retry_after: None,
                })),
        ),
    };
    Arc::new(ReqwestBoatControlApi::with_transport(Arc::new(transport)))
}

struct HeldTransport {
    resume: Arc<Notify>,
    inner: Unimock,
}

#[async_trait]
impl BoatHttpTransport for HeldTransport {
    async fn send(&self, request: BoatHttpRequest) -> error::Result<BoatHttpResponse> {
        let response = self.inner.send(request).await;
        self.resume.notified().await;
        response
    }
}

#[async_trait]
impl BoatRuntimeTransport for HeldTransport {
    async fn request(&self, request: BoatRuntimeRequest) -> error::Result<Vec<u8>> {
        let response = self.inner.request(request).await;
        self.resume.notified().await;
        response
    }

    async fn attach(&self, request: BoatRuntimeRequest) -> error::Result<BoatByteStream> {
        self.inner.attach(request).await
    }
}
