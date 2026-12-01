//! Virtual-time checks for transition deadlines and readiness.

use std::{future::pending, sync::Arc, time::Duration};

use async_trait::async_trait;
use sandbox_interface::{Error, ProviderRef, SandboxResumableLifecycle, SandboxState};
use serde_json::json;
use tokio::time::Instant;
use unimock::{MockFn, Unimock, matching};

use crate::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
    control::{api::InstaboxControlApiMock, client::ReqwestInstaboxControlApi, machine::Machine},
    error::Result,
    transport::{
        http::{InstaboxHttpResponse, InstaboxHttpTransport, InstaboxHttpTransportMock},
        request::InstaboxHttpRequest,
    },
};

#[tokio::test(start_paused = true)]
async fn pause_and_resume_budgets_include_the_initial_machine_read() {
    for (pause, available_seconds) in [(true, 120), (false, 180)] {
        let transport = HeldRead(Unimock::new(
            InstaboxHttpTransportMock::send
                .some_call(matching!(_))
                .returns(Ok(InstaboxHttpResponse {
                    status: 200,
                    body: Vec::new(),
                    retry_after: None,
                })),
        ));
        let control = ReqwestInstaboxControlApi::with_transport(Arc::new(transport));
        let backend = InstaboxSandboxBackend::with_clients(config(), Arc::new(control));
        let start = Instant::now();
        let target = ProviderRef::new("m_abcdefghijklmnopqrstuvwxyz");
        let result = if pause {
            backend.pause_sandbox(target).await
        } else {
            backend.resume_sandbox(target).await
        };
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{result:?}"
        );
        assert_eq!(start.elapsed(), Duration::from_secs(available_seconds));
    }
}

#[tokio::test(start_paused = true)]
async fn completed_resume_waits_out_a_stale_suspended_observation() {
    let control = Unimock::new((
        InstaboxControlApiMock::get_machine
            .next_call(matching!("m_abcdefghijklmnopqrstuvwxyz"))
            .returns(Ok(machine("suspended", false))),
        InstaboxControlApiMock::resume_machine
            .next_call(matching!("m_abcdefghijklmnopqrstuvwxyz", _))
            .returns(Ok(())),
        InstaboxControlApiMock::get_machine
            .next_call(matching!("m_abcdefghijklmnopqrstuvwxyz"))
            .returns(Ok(machine("suspended", false))),
        InstaboxControlApiMock::get_machine
            .next_call(matching!("m_abcdefghijklmnopqrstuvwxyz"))
            .returns(Ok(machine("running", true))),
    ));
    let backend = InstaboxSandboxBackend::with_clients(config(), Arc::new(control));
    let result = backend
        .resume_sandbox(ProviderRef::new("m_abcdefghijklmnopqrstuvwxyz"))
        .await;
    assert!(
        matches!(result, Ok(ref machine) if machine.state == SandboxState::Ready),
        "{result:?}"
    );
}

fn machine(state: &str, ready: bool) -> Machine {
    serde_json::from_value(json!({
        "id": "m_abcdefghijklmnopqrstuvwxyz",
        "name": "fixture-machine",
        "state": state,
        "runtime": {"ready": ready},
        "metadata": {"sandbox.lifetime": "idle_auto_pause"},
        "vault": false,
        "spec": {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
        "guestUser": "user",
    }))
    .unwrap()
}

struct HeldRead(Unimock);

#[async_trait]
impl InstaboxHttpTransport for HeldRead {
    async fn send(&self, request: InstaboxHttpRequest) -> Result<InstaboxHttpResponse> {
        self.0.send(request).await?;
        pending().await
    }
}

fn config() -> InstaboxAdapterConfig {
    InstaboxAdapterConfig::new(
        "fixture-backend",
        "fixture-key",
        [(
            "general".to_owned(),
            InstaboxProfile {
                size: InstaboxSize::new(4, 8192).unwrap(),
                allow_public_egress: true,
                denied_destinations: Vec::new(),
            },
        )]
        .into(),
        InstaboxRuntimeConventions::new("fixture-template").unwrap(),
    )
    .unwrap()
}
