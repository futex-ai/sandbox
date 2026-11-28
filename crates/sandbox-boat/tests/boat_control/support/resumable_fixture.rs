//! Keeps virtual time fixed while a request uses the local TLS socket.

use std::sync::Arc;

use async_trait::async_trait;
use sandbox_boat::{
    BoatAdapterError, BoatRuntimeConventions, BoatSandboxBackend,
    control::client::ReqwestBoatControlApi,
    transport::{
        http::{BoatHttpResponse, BoatHttpTransport, ReqwestBoatHttpTransport},
        request::BoatHttpRequest,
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
    let config = config(&fixture.origin).with_runtime_conventions(
        BoatRuntimeConventions::default()
            .with_idle_timeout_seconds(IDLE_TTL)
            .unwrap(),
    );
    let https = ReqwestBoatHttpTransport::with_settings(
        config.clone(),
        Default::default(),
        Some(&fixture.ca),
    )
    .unwrap();
    let control = ReqwestBoatControlApi::with_transport(Arc::new(FixedClockTransport(https)));
    BoatSandboxBackend::with_clients(config, Arc::new(control), Arc::new(Unimock::new(())))
}

struct FixedClockTransport(ReqwestBoatHttpTransport);

#[async_trait]
impl BoatHttpTransport for FixedClockTransport {
    async fn send(&self, request: BoatHttpRequest) -> Result<BoatHttpResponse, BoatAdapterError> {
        let mut keeper = JoinSet::new();
        keeper.spawn(async {
            loop {
                tokio::task::yield_now().await;
            }
        });
        self.0.send(request).await
    }
}

pub fn assert_no_unsafe_requests(requests: &[CapturedRequest]) {
    for request in requests {
        assert_ne!(request.method, "PATCH");
        assert!(request.body.get("force").is_none(), "{request:?}");
    }
}
