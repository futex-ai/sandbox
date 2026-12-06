//! Typed routes reject malformed inputs before attaching credentials.

use sandbox_instabox::{
    InstaboxAdapterError,
    transport::{
        http::InstaboxHttpTransport,
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
    },
};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    state::{MACHINE_ID, MACHINE_NAME, SNAPSHOT_ID},
    wire::Reply,
};

#[tokio::test]
async fn control_routes_use_fixed_paths_and_encode_inventory_filters() {
    let fixture = Fixture::start().await;
    let transport = fixture.transport(Default::default());
    let routes = [
        (
            InstaboxHttpRequest::get(InstaboxRoute::ListMachines {
                metadata: [
                    ("sandbox.deployment".to_owned(), "blue:green".to_owned()),
                    ("sandbox.owner".to_owned(), "a b".to_owned()),
                ]
                .into(),
                cursor: Some("next&limit=1".to_owned()),
                limit: Some(100),
            }),
            "GET",
            "/v1/machines?limit=100&metadata=sandbox.deployment%3Ablue%3Agreen&metadata=sandbox.owner%3Aa+b&cursor=next%26limit%3D1",
        ),
        (post(InstaboxRoute::CreateMachine), "POST", "/v1/machines"),
        (
            post(InstaboxRoute::SuspendMachine(MACHINE_ID.to_owned())),
            "POST",
            "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/suspend",
        ),
        (
            post(InstaboxRoute::ResumeMachine(MACHINE_ID.to_owned())),
            "POST",
            "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/resume",
        ),
        (
            post(InstaboxRoute::MachineSnapshots(MACHINE_ID.to_owned())),
            "POST",
            "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/snapshots",
        ),
        (
            InstaboxHttpRequest::get(InstaboxRoute::Snapshots),
            "GET",
            "/v1/snapshots",
        ),
        (
            InstaboxHttpRequest::get(InstaboxRoute::Snapshot(
                "im_abcdefghijklmnopqrstuvwxyz".to_owned(),
            )),
            "GET",
            "/v1/snapshots/im_abcdefghijklmnopqrstuvwxyz",
        ),
        (InstaboxHttpRequest::get(InstaboxRoute::Me), "GET", "/v1/me"),
    ];
    for (request, method, path) in routes {
        fixture.reply_once(method, path, Reply::json(200, json!({})));
        let response = transport.send(request).await;
        assert!(
            matches!(response, Ok(ref reply) if reply.status == 200),
            "{method} {path} produced {response:?}"
        );
    }
    let requests = fixture.captured();
    assert_eq!(requests.len(), 8);
    assert_eq!(
        requests[1].headers["idempotency-key"],
        "fixture-idempotency-key"
    );
    assert_eq!(requests[1].headers["content-type"], "application/json");
    assert_eq!(requests[1].body, json!({}));
}

#[tokio::test]
async fn confirmation_is_derived_from_each_delete_target() {
    let fixture = Fixture::start().await;
    let transport = fixture.transport(Default::default());
    for route in [
        InstaboxRoute::Machine(MACHINE_ID.to_owned()),
        InstaboxRoute::Snapshot(SNAPSHOT_ID.to_owned()),
    ] {
        transport
            .send(InstaboxHttpRequest {
                method: InstaboxHttpMethod::Delete,
                route,
                body: None,
                idempotency_key: Some("fixture-delete-key".to_owned()),
            })
            .await
            .unwrap();
    }
    transport
        .send(InstaboxHttpRequest::get(InstaboxRoute::Machine(
            MACHINE_ID.to_owned(),
        )))
        .await
        .unwrap();
    let requests = fixture.captured();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].method, "DELETE");
    assert_eq!(
        requests[0].path,
        "/v1/machines/m_abcdefghijklmnopqrstuvwxyz"
    );
    assert_eq!(
        requests[0]
            .headers
            .get("x-confirm-delete")
            .map(String::as_str),
        Some("m_abcdefghijklmnopqrstuvwxyz")
    );
    assert_eq!(
        requests[0]
            .headers
            .get("idempotency-key")
            .map(String::as_str),
        Some("fixture-delete-key")
    );
    assert_eq!(requests[1].method, "DELETE");
    assert_eq!(
        requests[1].path,
        "/v1/snapshots/sn_abcdefghijklmnopqrstuvwxyz"
    );
    assert_eq!(
        requests[1]
            .headers
            .get("x-confirm-delete")
            .map(String::as_str),
        Some("sn_abcdefghijklmnopqrstuvwxyz")
    );
    assert_eq!(requests[2].headers.get("x-confirm-delete"), None);
}

#[tokio::test]
async fn invalid_segments_methods_and_query_bounds_are_rejected_before_http() {
    let fixture = Fixture::start().await;
    let transport = fixture.transport(Default::default());
    for reference in [
        "",
        ".",
        "..",
        "%2e%2e",
        "box/name",
        "bad?query",
        "m_01234567890123456789012345",
    ] {
        let result = transport
            .send(InstaboxHttpRequest::get(InstaboxRoute::Machine(
                reference.to_owned(),
            )))
            .await;
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "machine reference {reference:?} produced {result:?}"
        );
    }
    let invalid = [
        post(InstaboxRoute::Me),
        post(InstaboxRoute::SuspendMachine(MACHINE_NAME.to_owned())),
        InstaboxHttpRequest {
            method: InstaboxHttpMethod::Delete,
            route: InstaboxRoute::Machine(MACHINE_NAME.to_owned()),
            body: None,
            idempotency_key: Some("valid-key".to_owned()),
        },
        InstaboxHttpRequest::get(InstaboxRoute::Snapshot("sn_/..".to_owned())),
        InstaboxHttpRequest::get(InstaboxRoute::Operation {
            id: "op_/..".to_owned(),
            wait: 0,
        }),
        InstaboxHttpRequest::get(InstaboxRoute::Operation {
            id: "op_0123".to_owned(),
            wait: 31,
        }),
        InstaboxHttpRequest::get(InstaboxRoute::ListMachines {
            metadata: Default::default(),
            cursor: None,
            limit: Some(0),
        }),
        InstaboxHttpRequest::get(InstaboxRoute::ListMachines {
            metadata: [("key:part".to_owned(), "value".to_owned())].into(),
            cursor: None,
            limit: None,
        }),
    ];
    for request in invalid {
        let result = transport.send(request).await;
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "{result:?}"
        );
    }
    assert_eq!(fixture.captured().len(), 0);
}

#[tokio::test]
async fn invalid_idempotency_keys_are_rejected_before_http() {
    let fixture = Fixture::start().await;
    let transport = fixture.transport(Default::default());
    for key in [
        None,
        Some(""),
        Some("with spaces"),
        Some("newline\r\n"),
        Some("non-ascii-é"),
        Some(&"k".repeat(201)),
    ] {
        let request = InstaboxHttpRequest {
            idempotency_key: key.map(str::to_owned),
            ..post(InstaboxRoute::CreateMachine)
        };
        let result = transport.send(request).await;
        assert!(
            matches!(result, Err(InstaboxAdapterError::InvalidRequest)),
            "key {key:?} produced {result:?}"
        );
    }
    assert_eq!(fixture.captured().len(), 0);
}

#[test]
fn request_debug_prints_only_method_body_length_and_key_presence() {
    let request = InstaboxHttpRequest {
        body: Some(b"private-body".to_vec()),
        ..post(InstaboxRoute::MachineSnapshots(MACHINE_ID.to_owned()))
    };
    assert_eq!(
        format!("{request:?}"),
        "InstaboxHttpRequest { method: Post, body_bytes: Some(12), has_idempotency_key: true }"
    );
}

fn post(route: InstaboxRoute) -> InstaboxHttpRequest {
    InstaboxHttpRequest {
        method: InstaboxHttpMethod::Post,
        route,
        body: Some(b"{}".to_vec()),
        idempotency_key: Some("fixture-idempotency-key".to_owned()),
    }
}
