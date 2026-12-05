//! Recover-only snapshot identity, bounded reads, and exact deletions.

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    BackendSnapshotInventory,
    BackendSnapshotRecovery::{InProgress, ReconciliationRequired, Recovered},
    Error, ProviderRef, ResourceKind, SandboxSnapshots, SnapshotState,
};
use serde_json::json;

use super::{
    create_tests::assert_adapter_error,
    snapshot_fixture::{
        CORRELATION, DESCRIPTION, NAME, OPERATION, OTHER_PIN, PINNED, TEMPLATE, capture_request,
        inspect_request, snapshot, template, with_field,
    },
    support::{
        API_KEY, BACKEND_ID, Fixture, INSTANCE_ID, Reply,
        assertions::{assert_requests, assert_unavailable},
    },
};

#[tokio::test]
async fn recovery_reads_only_and_requires_one_matching_published_revision() {
    let fixture = Fixture::start().await;
    let mut ready_without_history = template("ready");
    ready_without_history
        .as_object_mut()
        .unwrap()
        .remove("revisions");
    let cases = [
        (Reply::error(404, "not_found"), InProgress),
        (Reply::json(200, template("saving")), InProgress),
        (
            Reply::json(200, ready_without_history),
            Recovered(snapshot(SnapshotState::Ready)),
        ),
        (
            Reply::json(200, template("failed")),
            Recovered(snapshot(SnapshotState::Failed)),
        ),
        (
            with_field("description", json!("different source or correlation")),
            ReconciliationRequired,
        ),
        (with_field("scope", json!("system")), ReconciliationRequired),
        (with_field("revision", json!(2)), ReconciliationRequired),
        (
            with_field("revisions", json!([{ "revision": 2 }, { "revision": 1 }])),
            ReconciliationRequired,
        ),
        (
            with_field("revisions", json!([{"revision": 2}])),
            ReconciliationRequired,
        ),
        (with_field("revisions", json!([])), ReconciliationRequired),
    ];
    let count = cases.len();
    for (case, (reply, expected)) in cases.into_iter().enumerate() {
        fixture.server.reply(reply);
        let result = fixture
            .backend
            .recover_snapshot_create(capture_request())
            .await;
        assert_eq!(result.unwrap(), expected, "case {case}");
    }
    fixture
        .server
        .reply(with_field("name", json!("different-template")));
    let result = fixture
        .backend
        .recover_snapshot_create(capture_request())
        .await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == BACKEND_ID),
        "{result:?}"
    );
    assert_requests(&fixture, &vec![("GET", TEMPLATE); count + 1]);
}

#[tokio::test]
async fn template_inventory_inspection_and_delete_use_exact_identity() {
    let fixture = Fixture::start().await;
    let inventory = [
        (Reply::error(404, "not_found"), vec![]),
        (
            Reply::json(200, template("saving")),
            vec![ProviderRef::new(PINNED)],
        ),
        (
            with_field("description", json!(format!("{DESCRIPTION} "))),
            vec![],
        ),
        (with_field("scope", json!("system")), vec![]),
    ];
    for (reply, snapshots) in inventory {
        fixture.server.reply(reply);
        let result = fixture
            .backend
            .snapshot_inventory(ProviderRef::new(INSTANCE_ID), CORRELATION.to_owned())
            .await
            .unwrap();
        assert_eq!(result, BackendSnapshotInventory { snapshots });
    }

    for reply in [
        with_field("name", json!("different-template")),
        Reply::raw(200, b"not JSON".to_vec()),
        with_field("padding", json!("x".repeat(1024 * 1024))),
    ] {
        fixture.server.reply(reply);
        let result = fixture
            .backend
            .snapshot_inventory(ProviderRef::new(INSTANCE_ID), CORRELATION.to_owned())
            .await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == BACKEND_ID),
            "{result:?}"
        );
    }

    for (status, state) in [
        ("saving", SnapshotState::Creating),
        ("ready", SnapshotState::Ready),
        ("failed", SnapshotState::Failed),
    ] {
        fixture.server.reply(Reply::json(200, template(status)));
        assert_eq!(
            fixture
                .backend
                .inspect_snapshot(inspect_request())
                .await
                .unwrap(),
            snapshot(state)
        );
    }
    let result = fixture.backend.inspect_snapshot(inspect_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::NotFound {
                resource: ResourceKind::Snapshot
            })
        ),
        "{result:?}"
    );

    let mut wrong_ref = inspect_request();
    wrong_ref.provider_ref = ProviderRef::new(OTHER_PIN);
    let result = fixture.backend.inspect_snapshot(wrong_ref).await;
    assert!(
        matches!(
            result,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ),
        "{result:?}"
    );

    fixture.server.reply(with_field(
        "description",
        json!(format!("{DESCRIPTION} {API_KEY}")),
    ));
    let error = fixture
        .backend
        .inspect_snapshot(inspect_request())
        .await
        .unwrap_err();
    let diagnostics = format!("{error:?} {error}");
    assert!(!diagnostics.contains(API_KEY));
    assert!(!diagnostics.contains(CORRELATION));
    assert!(!diagnostics.contains(DESCRIPTION));
    assert!(
        matches!(
            error,
            Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            }
        ),
        "{error:?}"
    );

    let mut routes = vec![("GET", TEMPLATE); 12];
    assert_requests(&fixture, &routes);

    fixture.server.reply(Reply::error(404, "not_found"));
    let result = fixture
        .backend
        .delete_snapshot(ProviderRef::new(PINNED))
        .await;
    assert!(matches!(result, Ok(())), "{result:?}");
    routes.push(("GET", TEMPLATE));
    assert_requests(&fixture, &routes);

    fixture
        .server
        .reply(Reply::error(502, "provisioning_failed"));
    let error = fixture
        .backend
        .delete_snapshot(ProviderRef::new(PINNED))
        .await
        .unwrap_err();
    assert_unavailable(&error);
    routes.push(("GET", TEMPLATE));
    assert_requests(&fixture, &routes);

    for reply in [
        Reply::json(200, json!({"name": NAME, "deleted": true})),
        Reply::error(404, "not_found"),
    ] {
        fixture.server.reply(Reply::json(200, template("ready")));
        fixture.server.reply(reply);
        let result = fixture
            .backend
            .delete_snapshot(ProviderRef::new(PINNED))
            .await;
        assert!(matches!(result, Ok(())), "{result:?}");
        routes.extend([("GET", TEMPLATE), ("DELETE", TEMPLATE)]);
        assert_requests(&fixture, &routes);
    }
    for reply in [
        Reply::json(200, json!({"name": "different-template", "deleted": true})),
        Reply::json(200, json!({"name": NAME, "deleted": false})),
        Reply::error(403, "forbidden"),
    ] {
        fixture.server.reply(Reply::json(200, template("ready")));
        fixture.server.reply(reply);
        let error = fixture
            .backend
            .delete_snapshot(ProviderRef::new(PINNED))
            .await
            .unwrap_err();
        assert_unavailable(&error);
        routes.extend([("GET", TEMPLATE), ("DELETE", TEMPLATE)]);
        assert_requests(&fixture, &routes);
    }
    for invalid in [
        "workspace-shell@1",
        "sandbox-snapshot-EA971031795a85b855dca2bcec9029eb@1",
        "sandbox-snapshot-ea971031795a85b855dca2bcec9029eb@2",
        "sandbox-snapshot-ea971031795a85b855dca2bcec9029e@1",
    ] {
        let error = fixture
            .backend
            .delete_snapshot(ProviderRef::new(invalid))
            .await
            .unwrap_err();
        assert_adapter_error(&error, |error| {
            matches!(error, Agent37AdapterError::InvalidSnapshotRef)
        });
    }
    assert_requests(&fixture, &routes);
}

#[tokio::test]
async fn delete_refuses_templates_without_proof_of_a_single_owned_revision() {
    let other_capture =
        format!("operation={OPERATION} source=box0000002 correlation={CORRELATION} {API_KEY}");
    for (case, reply) in [
        (
            "second published revision",
            with_field("revisions", json!([{"revision": 2}, {"revision": 1}])),
        ),
        ("latest revision is two", with_field("revision", json!(2))),
        (
            "different capture",
            with_field("description", json!(other_capture)),
        ),
        (
            "malformed description",
            with_field("description", json!(CORRELATION)),
        ),
        ("system scope", with_field("scope", json!("system"))),
    ] {
        let fixture = Fixture::start().await;
        fixture.server.reply(reply);
        fixture
            .server
            .reply(Reply::json(200, json!({"name": NAME, "deleted": true})));
        let result = fixture
            .backend
            .delete_snapshot(ProviderRef::new(PINNED))
            .await;
        let Err(
            error @ Error::SnapshotReconciliationRequired {
                retained_sandbox: None,
            },
        ) = result
        else {
            panic!("{case}: {result:?}");
        };
        let diagnostics = format!("{error:?} {error}");
        assert!(!diagnostics.contains(CORRELATION));
        assert!(!diagnostics.contains(&other_capture));
        assert!(!diagnostics.contains(API_KEY));
        assert_requests(&fixture, &[("GET", TEMPLATE)]);
    }
}
