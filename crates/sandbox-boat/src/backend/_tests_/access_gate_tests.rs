//! Maintenance TTL reservation through a held control read.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use async_trait::async_trait;
use futures_util::poll;
use sandbox_interface::ProviderRef;
use serde_json::{Value, json};
use tokio::{sync::Notify, time};
use unimock::{MockFn, Unimock, matching};

use crate::{
    BoatAdapterConfig, BoatProfile, BoatRuntimeConventions,
    control::{client::ReqwestBoatControlApi, types::LIFETIME_LABEL},
    error,
    runtime::{
        api::{BoatRuntimeApiMock, HelperOutput},
        configured::{BoatRuntime, BoatTrustedRuntime, TrustedHelperCommand},
        control_support::mock_origin,
    },
    transport::{
        http::{BoatHttpResponse, BoatHttpTransport, BoatHttpTransportMock},
        request::{BoatHttpMethod, BoatHttpRequest},
    },
};

const ID: &str = "bx_abcdefgh";
const REMAINING: Duration = Duration::from_millis(6_750);

#[tokio::test(start_paused = true)]
async fn helper_reserves_only_the_budget_remaining_after_access_read() {
    let resume_read = Arc::new(Notify::new());
    let transport = HeldRead {
        resume: resume_read.clone(),
        mock: Unimock::new((
            BoatHttpTransportMock::send
                .next_call(matching!((request) if request.method == BoatHttpMethod::Get))
                .returns(Ok(reply("sandbox.info", json!(null)))),
            BoatHttpTransportMock::send
                .next_call(matching!((request) if request.method == BoatHttpMethod::Patch))
                .answers_arc(Arc::new(|_, request| {
                    let patch: Value =
                        serde_json::from_slice(request.body.as_deref().unwrap()).unwrap();
                    assert_eq!(patch, json!({"ttlSeconds": 7}));
                    Ok(reply("sandbox.updated", json!(7)))
                })),
        )),
    };
    let api = Unimock::new(
        BoatRuntimeApiMock::helper
            .next_call(matching!((id, _, remaining) if *id == ID && *remaining == REMAINING))
            .returns(Ok(HelperOutput {
                normal: true,
                exit_code: Some(0),
                stdout: "complete".to_owned(),
            })),
    );
    let runtime = BoatTrustedRuntime::new(
        config(),
        Arc::new(ReqwestBoatControlApi::with_transport(Arc::new(transport))),
        Arc::new(api),
    );

    let id = ProviderRef::new(ID);
    let command = TrustedHelperCommand::new("helper fixture".to_owned());
    let call = runtime.trusted_helper(&id, command, Duration::from_millis(10_500));
    tokio::pin!(call);
    assert!(poll!(call.as_mut()).is_pending());
    time::advance(Duration::from_millis(3_750)).await;
    resume_read.notify_one();
    assert_eq!(call.await.unwrap().stdout, "complete");
}

struct HeldRead {
    resume: Arc<Notify>,
    mock: Unimock,
}

#[async_trait]
impl BoatHttpTransport for HeldRead {
    async fn send(&self, request: BoatHttpRequest) -> error::Result<BoatHttpResponse> {
        if request.method == BoatHttpMethod::Get {
            self.resume.notified().await;
        }
        self.mock.send(request).await
    }
}

fn reply(kind: &str, ttl: Value) -> BoatHttpResponse {
    let body = json!({
        "ok": true, "type": kind, "sandbox": {
            "id": ID, "state": "ready", "snapshots": true, "ttlSeconds": ttl,
            "labels": {(LIFETIME_LABEL): "idle_auto_pause"}
        }
    });
    BoatHttpResponse {
        status: 200,
        body: body.to_string().into_bytes(),
        retry_after: None,
    }
}

fn config() -> BoatAdapterConfig {
    let profile = BoatProfile {
        provider_size: "default".to_owned(),
        allow_public_egress: true,
        denied_destinations: Vec::new(),
    };
    let conventions = BoatRuntimeConventions::default()
        .with_idle_timeout_seconds(5)
        .unwrap();
    BoatAdapterConfig::new(
        "boat",
        mock_origin(),
        "placeholder",
        BTreeMap::from([("general".to_owned(), profile)]),
    )
    .unwrap()
    .with_runtime_conventions(conventions)
}
