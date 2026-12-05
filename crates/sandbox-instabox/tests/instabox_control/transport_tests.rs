//! Verified TLS, redirect isolation, and bounded response delivery.

use std::{sync::Arc, time::Duration};

use sandbox_instabox::{
    InstaboxAdapterError,
    control::{api::InstaboxControlApi, client::ReqwestInstaboxControlApi},
    transport::{
        http::{InstaboxHttpTransport, ReqwestInstaboxHttpTransport},
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
        settings::InstaboxHttpSettings,
    },
};
use serde_json::json;
use tokio::sync::Notify;

use super::support::{
    fixture::Fixture,
    snapshots::{SNAPSHOT_LIST_PATH, SNAPSHOT_PATH},
    state::{MACHINE_ID, MACHINE_NAME, SNAPSHOT_ID},
    wire::{Body, Reply},
};

#[tokio::test]
async fn untrusted_server_certificate_prevents_credential_dispatch() {
    let fixture = Fixture::start().await;
    let transport = ReqwestInstaboxHttpTransport::new(fixture.config("fixture-key")).unwrap();
    let control = ReqwestInstaboxControlApi::with_transport(Arc::new(transport));
    let result = control.get_machine(MACHINE_ID).await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::Unavailable)),
        "{result:?}"
    );
    assert_eq!(fixture.captured().len(), 0);
}

#[tokio::test]
async fn redirects_to_another_trusted_origin_are_not_followed() {
    let origin = Fixture::start().await;
    let target = Fixture::start().await;
    let roots = [origin.ca.as_slice(), target.ca.as_slice()].concat();
    let transport = ReqwestInstaboxHttpTransport::with_settings(
        origin.config("fixture-key"),
        Default::default(),
        Some(&roots),
    )
    .unwrap();
    let mut redirect = Reply::json(307, json!({}));
    redirect.headers.push((
        "Location".to_owned(),
        format!("{}/v1/machines/fixture-machine", target.origin),
    ));
    origin.reply_once("GET", "/v1/machines/fixture-machine", redirect);

    let control = ReqwestInstaboxControlApi::with_transport(Arc::new(transport));
    let result = control.get_machine(MACHINE_NAME).await;
    assert_eq!(origin.captured().len(), 1);
    assert_eq!(target.captured().len(), 0);
    assert!(
        matches!(result, Err(InstaboxAdapterError::Unavailable)),
        "{result:?}"
    );
}

#[tokio::test]
async fn oversized_declared_length_is_rejected_before_the_body_arrives() {
    let fixture = Fixture::start().await;
    fixture.reply_once(
        "GET",
        "/v1/machines/fixture-machine",
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Incomplete {
                declared_length: 128,
                prefix: Vec::new(),
                stalled: None,
            },
        },
    );
    let result = fixture
        .control(small_body_limit())
        .get_machine(MACHINE_NAME)
        .await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::ResponseTooLarge)),
        "{result:?}"
    );

    fixture.reply_once(
        "GET",
        SNAPSHOT_PATH,
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Incomplete {
                declared_length: 1_048_577,
                prefix: Vec::new(),
                stalled: None,
            },
        },
    );
    let result = fixture
        .control(Default::default())
        .get_snapshot(SNAPSHOT_ID)
        .await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::ResponseTooLarge)),
        "snapshot detail over 1 MiB: {result:?}"
    );
}

#[tokio::test]
async fn cumulative_chunks_cannot_exceed_the_body_bound() {
    let fixture = Fixture::start().await;
    fixture.reply_once(
        "GET",
        "/v1/machines/fixture-machine",
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Chunked(vec![vec![b'a'; 20], vec![b'b'; 20]]),
        },
    );
    let result = fixture
        .control(small_body_limit())
        .get_machine(MACHINE_NAME)
        .await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::ResponseTooLarge)),
        "{result:?}"
    );

    fixture.reply_once(
        "GET",
        SNAPSHOT_LIST_PATH,
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Chunked(vec![vec![b' '; 20], br#"{"snapshots":[]}"#.to_vec()]),
        },
    );
    let result = fixture
        .control(InstaboxHttpSettings {
            max_snapshot_list_response_bytes: 32,
            ..Default::default()
        })
        .list_snapshots()
        .await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::ResponseTooLarge)),
        "snapshot list with a 32-byte limit: {result:?}"
    );
}

#[tokio::test]
async fn oversized_post_reply_remains_delivery_ambiguous() {
    let fixture = Fixture::start().await;
    fixture.reply_once(
        "POST",
        "/v1/machines",
        Reply::json(202, json!({"padding": "x".repeat(128)})),
    );
    let result = fixture.transport(small_body_limit()).send(create()).await;
    assert!(
        matches!(result, Err(InstaboxAdapterError::DeliveryAmbiguous)),
        "{result:?}"
    );
    assert_eq!(fixture.captured().len(), 1);
}

#[tokio::test]
async fn lost_response_is_delivery_ambiguous_only_for_post() {
    let fixture = Fixture::start().await;
    let transport = fixture.transport(Default::default());
    let deletion = InstaboxHttpRequest {
        route: InstaboxRoute::Machine(MACHINE_ID.to_owned()),
        method: InstaboxHttpMethod::Delete,
        body: None,
        idempotency_key: Some("fixture-delete-key".to_owned()),
    };
    for (method, path, request) in [
        ("POST", "/v1/machines", create()),
        (
            "DELETE",
            "/v1/machines/m_abcdefghijklmnopqrstuvwxyz",
            deletion,
        ),
    ] {
        fixture.reply_once(
            method,
            path,
            Reply {
                status: 202,
                headers: Vec::new(),
                body: Body::Incomplete {
                    declared_length: 12,
                    prefix: b"{}".to_vec(),
                    stalled: None,
                },
            },
        );
        let result = transport.send(request).await;
        assert!(
            matches!(
                (method, &result),
                ("POST", Err(InstaboxAdapterError::DeliveryAmbiguous))
                    | ("DELETE", Err(InstaboxAdapterError::Unavailable))
            ),
            "{method} produced {result:?}"
        );
    }
    assert_eq!(fixture.captured().len(), 2);
}

#[tokio::test]
async fn stalled_response_body_hits_the_read_timeout() {
    let fixture = Fixture::start().await;
    let stalled = Arc::new(Notify::new());
    fixture.reply_once(
        "GET",
        "/v1/machines/fixture-machine",
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Incomplete {
                declared_length: 12,
                prefix: b"{}".to_vec(),
                stalled: Some(Arc::clone(&stalled)),
            },
        },
    );
    let control = fixture.control(InstaboxHttpSettings {
        connect_timeout: Duration::from_secs(10),
        read_timeout: Duration::from_millis(200),
        request_timeout: Duration::from_secs(10),
        ..Default::default()
    });
    let result = tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(stalled.notified(), control.get_machine(MACHINE_NAME))
    })
    .await;
    assert!(
        matches!(result, Ok(((), Err(InstaboxAdapterError::Unavailable)))),
        "{result:?}"
    );
    assert_eq!(fixture.captured().len(), 1);
}

fn small_body_limit() -> InstaboxHttpSettings {
    InstaboxHttpSettings {
        max_response_bytes: 32,
        ..Default::default()
    }
}

fn create() -> InstaboxHttpRequest {
    InstaboxHttpRequest {
        method: InstaboxHttpMethod::Post,
        route: InstaboxRoute::CreateMachine,
        body: Some(b"{}".to_vec()),
        idempotency_key: Some("fixture-create-key".to_owned()),
    }
}
