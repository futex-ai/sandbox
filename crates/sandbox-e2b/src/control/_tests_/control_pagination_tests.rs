//! Cursor pagination tests for provider inventory and snapshot lookup.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

use sandbox_interface::{
    BackendCreateSnapshotRequest, BackendInspectSnapshotRequest, BackendSnapshot,
    BackendSnapshotRecovery, OperationId, ProviderRef, SandboxSnapshots, SnapshotId, SnapshotState,
};
use unimock::{MockFn, Unimock, matching};
use uuid::Uuid;

use crate::{
    E2bAdapterConfig, E2bAdapterError, E2bControlApi, E2bProfile, E2bSandboxBackend,
    SandboxMetadata,
    SnapshotNameFilter::{CorrelationPrefix, Exact},
    control::http::{E2bHttpTransport, HttpRequest, HttpResponse, send},
};

use super::ReqwestE2bControlApi;

type RecordedRequests = Arc<Mutex<Vec<HttpRequest>>>;

impl ReqwestE2bControlApi {
    fn with_pagination_transport(transport: Arc<dyn E2bHttpTransport>) -> Self {
        Self {
            transport,
            sandbox_domain: "e2b.app".to_owned(),
            idle_timeout_seconds: 600,
            lifetime_metadata_key: "sandbox_lifetime".to_owned(),
        }
    }
}

#[tokio::test]
async fn sandbox_inventory_consumes_every_cursor_page() {
    let (client, requests) = recording_client(vec![
        page(
            r#"[{"sandboxID":"sandbox-one","state":"running"}]"#,
            Some("cursor/one"),
        ),
        page(r#"[{"sandboxID":"sandbox-two","state":"paused"}]"#, None),
    ]);

    let rows = client
        .list_sandboxes(SandboxMetadata::new())
        .await
        .expect("all sandbox pages should be returned");

    assert_eq!(rows.len(), 2);
    assert_eq!(
        query_value(&requests, 1, "nextToken").as_deref(),
        Some("cursor/one")
    );
}

#[tokio::test]
async fn snapshot_inventory_and_lookup_consume_every_cursor_page() {
    let first = r#"[
        {"snapshotID":"team/first:one","names":["team/849acbcc163935d31e8d3675-ffffffffffffffffffffffffffffffff:one"]},
        {"snapshotID":"team/unrelated:one","names":["team/849acbcc163935d31e8d3675-short:one"]}
    ]"#;
    let target = r#"[
        {"snapshotID":"team/target:one","names":["team/849acbcc163935d31e8d3675-0123456789abcdef0123456789abcdef:one"]}
    ]"#;
    let (client, requests) = recording_client(vec![
        page(first, Some("list-cursor")),
        page(target, None),
        page(first, Some("get-cursor")),
        page(target, None),
        page(first, None),
    ]);
    let filter = CorrelationPrefix("849acbcc163935d31e8d3675-");

    let listed = client
        .list_snapshots("source", filter)
        .await
        .expect("all matching snapshot pages should be returned");
    let found = client
        .get_snapshot("source", filter, "team/target:one")
        .await
        .expect("snapshot lookup should search filtered later pages");

    assert_eq!(
        listed
            .iter()
            .map(|row| row.snapshot_id.as_str())
            .collect::<Vec<_>>(),
        ["team/first:one", "team/target:one"]
    );
    assert_eq!(found.snapshot_id, "team/target:one");
    assert!(matches!(
        client
            .get_snapshot("source", filter, "team/unrelated:one")
            .await,
        Err(E2bAdapterError::NotFound)
    ));
    assert_eq!(
        query_value(&requests, 1, "nextToken").as_deref(),
        Some("list-cursor")
    );
    assert_eq!(
        query_value(&requests, 3, "nextToken").as_deref(),
        Some("get-cursor")
    );
    assert_eq!(
        query_value(&requests, 2, "sandboxID").as_deref(),
        Some("source")
    );
    assert_eq!(
        query_value(&requests, 3, "sandboxID").as_deref(),
        Some("source")
    );
}

#[tokio::test]
async fn snapshot_inspection_lookup_accepts_the_exact_legacy_alias_version() {
    let response = r#"[
        {"snapshotID":"team/shared-capture:other","names":["team/shared-capture:other"]},
        {"snapshotID":"team/shared-capture:old","names":["team/shared-capture:old"]}
    ]"#;
    let (client, requests) = recording_client(vec![page(response, None)]);
    let target = ProviderRef::new("team/shared-capture:old");
    let result = snapshot_backend(client)
        .inspect_snapshot(BackendInspectSnapshotRequest {
            provider_ref: target.clone(),
            source_provider_ref: ProviderRef::new("source"),
            correlation_name: "shared-capture".to_owned(),
        })
        .await;
    assert!(
        matches!(result, Ok(ref snapshot) if snapshot.provider_ref == target
        && snapshot.state == SnapshotState::Ready),
        "{result:?}"
    );
    assert_eq!(requests.lock().unwrap().len(), 1);
    assert_eq!(
        query_value(&requests, 0, "sandboxID").as_deref(),
        Some("source")
    );
}

#[tokio::test]
async fn snapshot_recovery_waits_for_its_operation_alias_before_reconnecting() {
    let other_snapshots = r#"[
        {"snapshotID":"team/shared-capture:old","names":["team/shared-capture:old"]},
        {"snapshotID":"team/4a04b74989eeacad5aed90ce-11111111111111111111111111111111:one",
         "names":["team/4a04b74989eeacad5aed90ce-11111111111111111111111111111111:one"]}
    ]"#;
    let own_snapshot = r#"[
        {"snapshotID":"team/4a04b74989eeacad5aed90ce-0123456789abcdef0123456789abcdef:two",
         "names":["team/4a04b74989eeacad5aed90ce-0123456789abcdef0123456789abcdef:two"]}
    ]"#;
    let (client, requests) = recording_client(vec![
        page(other_snapshots, None),
        page(other_snapshots, Some("next")),
        page(own_snapshot, None),
        page(r#"{"sandboxID":"source","state":"paused"}"#, None),
        page(
            r#"{"sandboxID":"source","envdAccessToken":"envd","trafficAccessToken":"traffic"}"#,
            None,
        ),
    ]);
    let backend = snapshot_backend(client);
    let request = BackendCreateSnapshotRequest {
        snapshot_id: SnapshotId::new(),
        operation_id: OperationId::from_uuid(Uuid::from_u128(
            0x01234567_89ab_cdef_0123_456789abcdef,
        )),
        source_provider_ref: ProviderRef::new("source"),
        correlation_name: "shared-capture".to_owned(),
        before: Default::default(),
    };

    assert_eq!(
        backend
            .recover_snapshot_create(request.clone())
            .await
            .unwrap(),
        BackendSnapshotRecovery::InProgress,
        "another operation's snapshot must not settle this capture"
    );
    assert_eq!(requests.lock().unwrap().len(), 1);

    assert_eq!(
        backend.recover_snapshot_create(request).await.unwrap(),
        BackendSnapshotRecovery::Recovered(BackendSnapshot {
            provider_ref: ProviderRef::new(
                "team/4a04b74989eeacad5aed90ce-0123456789abcdef0123456789abcdef:two",
            ),
            state: SnapshotState::Ready,
        })
    );
    assert_eq!(
        query_value(&requests, 2, "sandboxID").as_deref(),
        Some("source")
    );
    let calls = requests.lock().unwrap();
    assert_eq!(calls.len(), 5);
    assert_eq!(calls[4].path_and_query, "/sandboxes/source/connect");
}

#[tokio::test]
async fn repeated_inventory_cursor_is_rejected() {
    let (client, _) = recording_client(vec![
        page("[]", Some("repeated")),
        page("[]", Some("repeated")),
    ]);

    assert!(matches!(
        client.list_sandboxes(SandboxMetadata::new()).await,
        Err(E2bAdapterError::InvalidPagination)
    ));
}

#[tokio::test]
async fn snapshot_inventory_rejects_unusable_provider_identities() {
    for snapshot_id in ["", ".", ".."] {
        let body =
            format!(r#"[{{"snapshotID":"{snapshot_id}","names":["team/sandbox-operation:one"]}}]"#);
        let (client, _) = recording_client(vec![page(&body, None)]);

        assert!(matches!(
            client
                .list_snapshots("source", Exact("sandbox-operation"))
                .await,
            Err(E2bAdapterError::Unavailable)
        ));
    }
}

fn snapshot_backend(client: ReqwestE2bControlApi) -> E2bSandboxBackend {
    let config = E2bAdapterConfig::new(
        "e2b-fixture",
        "https://api.e2b.app",
        "fixture-key",
        HashMap::from([(
            "general".to_owned(),
            E2bProfile {
                template: "base".to_owned(),
                allow_public_egress: false,
                denied_destinations: vec!["203.0.113.10/32".to_owned()],
            },
        )]),
        600,
    )
    .unwrap();
    E2bSandboxBackend::with_transports(config, Arc::new(client), Arc::new(Unimock::new(())))
}

fn recording_client(responses: Vec<HttpResponse>) -> (ReqwestE2bControlApi, RecordedRequests) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let responses = Arc::new(Mutex::new(VecDeque::from(responses)));
    let transport: Arc<dyn E2bHttpTransport> =
        Arc::new(Unimock::new(send.each_call(matching!(_)).answers_arc({
            let requests = requests.clone();
            let responses = responses.clone();
            Arc::new(move |_, request: HttpRequest| {
                requests.lock().expect("request lock").push(request);
                Ok(responses
                    .lock()
                    .expect("response lock")
                    .pop_front()
                    .expect("unexpected control request"))
            })
        })));
    (
        ReqwestE2bControlApi::with_pagination_transport(transport),
        requests,
    )
}

fn page(body: &str, next_token: Option<&str>) -> HttpResponse {
    HttpResponse {
        status: 200,
        body: body.as_bytes().to_vec(),
        next_token: next_token.map(str::to_owned),
    }
}

fn query_value(requests: &RecordedRequests, index: usize, key: &str) -> Option<String> {
    let request = requests.lock().expect("request lock")[index].clone();
    let query = request.path_and_query.split_once('?')?.1;
    let values = url::form_urlencoded::parse(query.as_bytes()).collect::<HashMap<_, _>>();
    values.get(key).map(ToString::to_string)
}
