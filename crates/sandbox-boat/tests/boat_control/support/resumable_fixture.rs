//! Keeps virtual time fixed while a request uses the local TLS socket.

use std::sync::Arc;

use async_trait::async_trait;
use sandbox_boat::{
    BoatAdapterConfig, BoatAdapterError, BoatRuntimeConventions, BoatSandboxBackend,
    control::client::ReqwestBoatControlApi,
    runtime::{client::HttpsBoatRuntimeApi, configured::BoatTrustedRuntime},
    transport::{
        http::{BoatHttpResponse, BoatHttpTransport, ReqwestBoatHttpTransport},
        request::BoatHttpRequest,
        runtime::{BoatByteStream, BoatRuntimeRequest, BoatRuntimeTransport},
    },
};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use unimock::Unimock;

use super::{
    fixture::{Fixture, config},
    state::{CAPTURE_SOURCE, sandbox},
    wire::CapturedRequest,
};

pub const IDLE_TTL: u32 = 733;

pub fn archived_sandbox() -> Value {
    let mut row = sandbox(
        CAPTURE_SOURCE,
        json!({"sandbox.lifetime":"idle_auto_pause"}),
        true,
    );
    row["state"] = json!("archived");
    row["stop"] = json!({"status":"completed","forced":false});
    row
}

pub fn with_virtual_time(fixture: &Fixture) -> BoatSandboxBackend {
    let (config, transport) = fixed_clock_transport(fixture, IDLE_TTL);
    let control = Arc::new(ReqwestBoatControlApi::with_transport(transport));
    BoatSandboxBackend::with_clients(config, control, Arc::new(Unimock::new(())))
}

pub fn with_virtual_time_and_idle_timeout(
    fixture: &Fixture,
    idle_seconds: u32,
) -> BoatSandboxBackend {
    let (config, transport) = fixed_clock_transport(fixture, idle_seconds);
    let control = Arc::new(ReqwestBoatControlApi::with_transport(transport.clone()));
    let runtime = Arc::new(BoatTrustedRuntime::new(
        config.clone(),
        control.clone(),
        Arc::new(HttpsBoatRuntimeApi::new(transport)),
    ));
    BoatSandboxBackend::with_trusted_runtime(config, control, runtime)
}

fn fixed_clock_transport(
    fixture: &Fixture,
    idle_seconds: u32,
) -> (BoatAdapterConfig, Arc<FixedClockTransport>) {
    let config = config(&fixture.origin).with_runtime_conventions(
        BoatRuntimeConventions::default()
            .with_idle_timeout_seconds(idle_seconds)
            .unwrap(),
    );
    let https = ReqwestBoatHttpTransport::with_settings(
        config.clone(),
        Default::default(),
        Some(&fixture.ca),
    )
    .unwrap();
    (config, Arc::new(FixedClockTransport(https)))
}

struct FixedClockTransport(ReqwestBoatHttpTransport);

#[async_trait]
impl BoatHttpTransport for FixedClockTransport {
    async fn send(&self, request: BoatHttpRequest) -> Result<BoatHttpResponse, BoatAdapterError> {
        let _keeper = hold_time();
        self.0.send(request).await
    }
}

#[async_trait]
impl BoatRuntimeTransport for FixedClockTransport {
    async fn request(&self, request: BoatRuntimeRequest) -> Result<Vec<u8>, BoatAdapterError> {
        let _keeper = hold_time();
        self.0.request(request).await
    }

    async fn attach(
        &self,
        request: BoatRuntimeRequest,
    ) -> Result<BoatByteStream, BoatAdapterError> {
        let _keeper = hold_time();
        self.0.attach(request).await
    }
}

fn hold_time() -> JoinSet<()> {
    let mut keeper = JoinSet::new();
    keeper.spawn(async {
        loop {
            tokio::task::yield_now().await;
        }
    });
    keeper
}

pub fn assert_no_unsafe_requests(requests: &[CapturedRequest]) {
    for request in requests {
        assert_ne!(request.method, "PATCH");
        assert!(request.body.get("force").is_none(), "{request:?}");
    }
}
