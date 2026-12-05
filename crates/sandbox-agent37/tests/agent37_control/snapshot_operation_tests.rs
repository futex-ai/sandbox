//! Operation proof in the template description of a saved snapshot.

use sandbox_interface::{
    BackendSnapshotInventory,
    BackendSnapshotRecovery::{ReconciliationRequired, Recovered},
    Error, ProviderRef, SandboxSnapshots, SnapshotState,
};
use serde_json::json;

use super::{
    snapshot_fixture::{
        CORRELATION, DESCRIPTION, NAME, NO_OPERATION, OTHER_OPERATION, PINNED, TEMPLATE,
        capture_request, inspect_request, snapshot, with_field,
    },
    support::{Fixture, INSTANCE_ID, Reply, assertions::assert_requests},
};

#[tokio::test]
async fn recovery_adopts_only_a_template_that_records_the_exact_operation() {
    let fixture = Fixture::start().await;
    let uppercase = DESCRIPTION.replace("0190c8e2", "0190C8E2");
    let cases = [
        (
            "exact operation",
            DESCRIPTION,
            Recovered(snapshot(SnapshotState::Ready)),
        ),
        ("another operation", OTHER_OPERATION, ReconciliationRequired),
        ("no operation", NO_OPERATION, ReconciliationRequired),
        (
            "non-canonical operation",
            &uppercase,
            ReconciliationRequired,
        ),
    ];
    let count = cases.len();
    for (case, description, expected) in cases {
        fixture
            .server
            .reply(with_field("description", json!(description)));
        let result = fixture
            .backend
            .recover_snapshot_create(capture_request())
            .await;
        assert_eq!(result.unwrap(), expected, "{case}");
    }
    assert_requests(&fixture, &vec![("GET", TEMPLATE); count]);
}

#[tokio::test]
async fn inventory_and_inspection_accept_any_operation_but_refuse_a_description_without_one() {
    let fixture = Fixture::start().await;
    for (description, snapshots) in [
        (OTHER_OPERATION, vec![ProviderRef::new(PINNED)]),
        (NO_OPERATION, vec![]),
    ] {
        fixture
            .server
            .reply(with_field("description", json!(description)));
        let result = fixture
            .backend
            .snapshot_inventory(ProviderRef::new(INSTANCE_ID), CORRELATION.to_owned())
            .await;
        assert_eq!(
            result.unwrap(),
            BackendSnapshotInventory { snapshots },
            "{description}"
        );
    }

    fixture
        .server
        .reply(with_field("description", json!(OTHER_OPERATION)));
    let result = fixture.backend.inspect_snapshot(inspect_request()).await;
    assert_eq!(result.unwrap(), snapshot(SnapshotState::Ready));

    fixture
        .server
        .reply(with_field("description", json!(NO_OPERATION)));
    let result = fixture.backend.inspect_snapshot(inspect_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ),
        "{result:?}"
    );
    assert_requests(&fixture, &[("GET", TEMPLATE); 4]);
}

#[tokio::test]
async fn delete_keeps_a_template_whose_description_names_no_operation() {
    let fixture = Fixture::start().await;
    fixture
        .server
        .reply(with_field("description", json!(NO_OPERATION)));
    fixture
        .server
        .reply(Reply::json(200, json!({"name": NAME, "deleted": true})));
    let result = fixture
        .backend
        .delete_snapshot(ProviderRef::new(PINNED))
        .await;
    assert!(
        matches!(
            result,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ),
        "{result:?}"
    );
    assert_requests(&fixture, &[("GET", TEMPLATE)]);
}
