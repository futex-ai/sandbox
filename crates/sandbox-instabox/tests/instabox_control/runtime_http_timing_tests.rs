//! Runtime HTTPS deadlines, keepalive replies, and body stalls.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_instabox::{
    InstaboxAdapterError,
    transport::{runtime::InstaboxRuntimeTransport, settings::InstaboxHttpSettings},
};
use serde_json::json;

use super::{
    runtime_timing_tests::ManualClock,
    runtime_transport_tests::{EXEC, trusted_request},
    support::{
        fixture::Fixture,
        state::MACHINE_ID,
        wire::{Body, Reply, ReplyHold, Segment},
    },
};

#[tokio::test]
async fn quiet_runtime_exec_waits_for_reply_headers_past_the_control_read_timeout() {
    let fixture = Fixture::start().await;
    let hold = ReplyHold::default();
    let bytes = br#"{"exitCode":0,"timedOut":false,"truncated":false,"stdout":"","stderr":""}"#;
    fixture.reply_once(
        "POST",
        EXEC,
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::HeadHeld {
                bytes: bytes.to_vec(),
                hold: hold.clone(),
            },
        },
    );
    let transport = fixture.transport(Default::default());
    let _clock = ManualClock::pause();
    let result =
        tokio::spawn(async move { transport.exec(trusted_request(MACHINE_ID), 1024).await });
    hold.received.notified().await;
    tokio::time::advance(Duration::from_secs(36)).await;
    hold.resume.notify_one();
    assert_eq!(result.await.unwrap().unwrap(), bytes);
    assert_eq!(fixture.captured().len(), 1);
}

#[tokio::test]
async fn synchronous_exec_requests_keepalive_and_accepts_leading_whitespace() {
    let fixture = Fixture::start().await;
    let expected = json!({"exitCode":0,"timedOut":false,"truncated":false,"stdout":"","stderr":""});
    fixture.reply_once(
        "POST",
        EXEC,
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Chunked(vec![
                b"\n".to_vec(),
                b"\n".to_vec(),
                serde_json::to_vec(&expected).unwrap(),
            ]),
        },
    );
    let result = fixture
        .transport(Default::default())
        .exec(trusted_request(MACHINE_ID), 1024)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&result).unwrap(),
        expected
    );
    assert_eq!(
        fixture.captured()[0]
            .headers
            .get("x-instabox-exec-keepalive")
            .map(String::as_str),
        Some("1")
    );
}

#[tokio::test]
async fn error_envelope_in_keepalive_success_status_is_delivery_ambiguous() {
    let fixture = Fixture::start().await;
    let error = json!({"status":429,"error":{"code":"quota_exceeded","retryable":true}});
    fixture.reply_once(
        "POST",
        EXEC,
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Chunked(vec![b"\n".to_vec(), serde_json::to_vec(&error).unwrap()]),
        },
    );
    let result = fixture
        .transport(Default::default())
        .exec(trusted_request(MACHINE_ID), 1024)
        .await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::DeliveryAmbiguous)),
        "{result:?}"
    );
    assert_eq!(fixture.captured().len(), 1);
}

#[tokio::test]
async fn stalled_sse_body_uses_the_runtime_stall_limit_after_receiving_data() {
    let fixture = Fixture::start().await;
    fixture.reply_once(
        "POST",
        EXEC,
        Reply {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/event-stream".to_owned())],
            body: Body::Streaming {
                segments: vec![Segment {
                    bytes: b": ping\n\n".to_vec(),
                    wait: None,
                    sent: None,
                }],
                stall: true,
            },
        },
    );
    let transport = fixture.transport(InstaboxHttpSettings {
        read_timeout: Duration::from_secs(1),
        ..Default::default()
    });
    let _clock = ManualClock::pause();
    let mut bytes = transport.stream(trusted_request(MACHINE_ID)).await.unwrap();
    assert!(matches!(bytes.next().await, Some(Ok(bytes)) if bytes == b": ping\n\n"));
    let mut next = std::pin::pin!(bytes.next());
    assert!(futures_util::poll!(next.as_mut()).is_pending());
    tokio::time::advance(Duration::from_secs(34)).await;
    assert!(futures_util::poll!(next.as_mut()).is_pending());
    tokio::time::advance(Duration::from_millis(1001)).await;
    assert!(matches!(
        futures_util::poll!(next.as_mut()),
        std::task::Poll::Ready(Some(Err(InstaboxAdapterError::DeliveryAmbiguous)))
    ));
}
