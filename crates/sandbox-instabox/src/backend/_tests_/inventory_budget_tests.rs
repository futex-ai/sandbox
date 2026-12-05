//! Virtual-time checks for the managed inventory deadline.

use std::{
    future::pending,
    sync::Arc,
    time::{Duration, SystemTime},
};

use async_trait::async_trait;
use chrono::DateTime;
use sandbox_interface::{Error, SandboxLifecycle};
use serde_json::json;
use tokio::time::{Instant, sleep, timeout};
use unimock::{MockFn, Unimock, matching};

use crate::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
    backend::clock::InstaboxClockMock,
    control::client::ReqwestInstaboxControlApi,
    error::Result,
    transport::{
        http::{InstaboxHttpResponse, InstaboxHttpTransport, InstaboxHttpTransportMock},
        request::{InstaboxHttpRequest, InstaboxRoute},
    },
};

const MACHINE_ID: &str = "m_abcdefghijklmnopqrstuvwxyz";

#[tokio::test(start_paused = true)]
async fn inventory_deadline_includes_listing_and_pending_history() {
    let transport = HeldHistory(Unimock::new((
        InstaboxHttpTransportMock::send
            .next_call(matching!(_))
            .answers(&|_, request| {
                assert!(matches!(request.route, InstaboxRoute::ListMachines { .. }));
                Ok(InstaboxHttpResponse {
                    status: 200,
                    body: serde_json::to_vec(&json!({
                        "machines": [{
                            "id": MACHINE_ID, "name": "test-machine", "state": "suspended",
                            "runtime": {"ready": false}, "vault": false, "guestUser": "user",
                            "spec": {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
                            "metadata": {"sandbox.deployment": "fixture-deployment", "sandbox.lifetime": "one_shot", "sandbox.ttl": "60"},
                            "createdAt": "2026-12-03T12:00:00Z", "deleteAt": "2026-12-03T12:01:00Z",
                            "autoSuspendAfterSeconds": null, "maxRunMinutes": -1,
                        }],
                        "nextCursor": null,
                    })).unwrap(),
                    retry_after: None,
                })
            }),
        InstaboxHttpTransportMock::send
            .next_call(matching!(_))
            .answers(&|_, request| {
                assert!(request.route == InstaboxRoute::MachineLogs(MACHINE_ID.to_owned()));
                Ok(InstaboxHttpResponse { status: 200, body: Vec::new(), retry_after: None })
            }),
    )));
    let control = ReqwestInstaboxControlApi::with_transport(Arc::new(transport));
    let now: SystemTime = DateTime::parse_from_rfc3339("2026-12-03T12:00:30Z")
        .unwrap()
        .into();
    let clock = Unimock::new(InstaboxClockMock::now.each_call(matching!()).returns(now));
    let backend = InstaboxSandboxBackend::with_clients(config(), Arc::new(control))
        .with_clock(Arc::new(clock));

    let start = Instant::now();
    let result = timeout(
        Duration::from_secs(90),
        backend.list_managed_sandboxes("fixture-deployment".to_owned()),
    )
    .await;
    assert!(
        matches!(result, Ok(Err(Error::BackendUnavailable { ref backend_id })) if backend_id == "fixture-backend"),
        "expected the inventory deadline to end the pending read, got {result:?}"
    );
    assert_eq!(start.elapsed(), Duration::from_secs(60));
}

struct HeldHistory(Unimock);

#[async_trait]
impl InstaboxHttpTransport for HeldHistory {
    async fn send(&self, request: InstaboxHttpRequest) -> Result<InstaboxHttpResponse> {
        let listing = matches!(&request.route, InstaboxRoute::ListMachines { .. });
        let reply = self.0.send(request).await?;
        if listing {
            sleep(Duration::from_secs(20)).await;
            Ok(reply)
        } else {
            pending().await
        }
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
