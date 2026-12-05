//! Virtual-time checks for retryable delete conflicts without an operation ID.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use tokio::time::Instant;
use unimock::{MockFn, Unimock, matching};

use crate::{
    control::{api::InstaboxControlApi, client::ReqwestInstaboxControlApi},
    error::Error,
    transport::http::{InstaboxHttpResponse, InstaboxHttpTransportMock},
};

const MACHINE_ID: &str = "m_aaaaaaaaaaaaaaaaaaaaaaaaab";

#[tokio::test(start_paused = true)]
async fn retryable_delete_conflict_uses_body_header_or_one_second() {
    for (body_delay, header, expected) in [
        (Some(2), Some("3"), 2),
        (None, Some("3"), 3),
        (None, None, 1),
    ] {
        let start = Instant::now();
        let transport = Unimock::new((
            InstaboxHttpTransportMock::send
                .next_call(matching!(_))
                .returns(Ok(conflict(body_delay, header))),
            InstaboxHttpTransportMock::send
                .next_call(matching!(_))
                .returns(Ok(InstaboxHttpResponse {
                    status: 404,
                    body: Vec::new(),
                    retry_after: None,
                })),
        ));
        let client = ReqwestInstaboxControlApi::with_transport(Arc::new(transport));
        let result = client.delete_machine(MACHINE_ID).await;
        assert!(matches!(result, Ok(())), "{result:?}");
        assert_eq!(start.elapsed(), Duration::from_secs(expected));
    }
}

#[tokio::test(start_paused = true)]
async fn destroy_budget_expires_during_a_long_conflict_delay() {
    let start = Instant::now();
    let transport = Unimock::new(
        InstaboxHttpTransportMock::send
            .some_call(matching!(_))
            .returns(Ok(conflict(Some(u64::MAX), None))),
    );
    let client = ReqwestInstaboxControlApi::with_transport(Arc::new(transport));
    let result = client.delete_machine(MACHINE_ID).await;
    assert!(matches!(result, Err(Error::Unavailable)), "{result:?}");
    assert_eq!(start.elapsed(), Duration::from_secs(120));
}

fn conflict(body_delay: Option<u64>, header: Option<&str>) -> InstaboxHttpResponse {
    InstaboxHttpResponse {
        status: 409,
        body: serde_json::to_vec(&json!({
            "error": {
                "code": "operation_conflict",
                "retryable": true,
                "operationId": null,
                "message": "fixture conflict",
                "requestId": "fixture-request",
                "retryAfterSeconds": body_delay,
            },
        }))
        .unwrap(),
        retry_after: header.map(str::to_owned),
    }
}
