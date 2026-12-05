//! Exact snapshot dispatch and refused, ambiguous, or pre-existing capture outcomes.

use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{
    BackendSnapshot, BackendSnapshotCreateOutcome, BackendSnapshotRecovery, BillingRefusalReason,
    Error, ProviderRef, SandboxSnapshots, SnapshotCaptureRefusal, SnapshotState,
};
use serde_json::json;

use super::{
    create_tests::idle_body,
    snapshot_fixture::{
        CAPTURE, DESCRIPTION, NAME, OTHER_OPERATION, PINNED, SOURCE, TEMPLATE, capture_request,
        template,
    },
    support::{
        CREATED, Fixture, INSTANCE_ID, Reply,
        assertions::{assert_requests, assert_unavailable},
        config, instance_for,
    },
};

#[tokio::test]
async fn capture_sends_exact_digest_name_description_and_revision_one_reference() {
    for (prefix, name, status, state) in [
        ("sandbox-snapshot-", NAME, "saving", SnapshotState::Creating),
        (
            "build-image-",
            "build-image-ea971031795a85b855dca2bcec9029eb",
            "ready",
            SnapshotState::Ready,
        ),
        ("sandbox-snapshot-", NAME, "failed", SnapshotState::Failed),
    ] {
        let conventions = Agent37RuntimeConventions::default()
            .with_snapshot_name_prefix(prefix)
            .unwrap();
        let fixture =
            Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await;
        let mut reply = template(status);
        reply["name"] = json!(name);
        reply.as_object_mut().unwrap().remove("revisions");
        script_capture(&fixture, Reply::json(201, reply));
        let result = fixture
            .backend
            .create_snapshot(capture_request())
            .await
            .unwrap();
        assert_requests(
            &fixture,
            &[
                ("GET", &format!("/v1/templates/{name}")),
                ("GET", SOURCE),
                ("POST", CAPTURE),
            ],
        );
        assert_eq!(
            fixture.server.requests()[2].body,
            json!({"name": name, "description": DESCRIPTION})
        );
        assert_eq!(
            result,
            BackendSnapshotCreateOutcome::Created(BackendSnapshot {
                provider_ref: ProviderRef::new(format!("{name}@1")),
                state,
            })
        );
    }
}

#[tokio::test]
async fn capture_does_not_dispatch_for_prior_inventory_or_a_taken_name() {
    let fixture = Fixture::start().await;
    let mut prior = capture_request();
    prior.before.snapshots.push(ProviderRef::new(PINNED));
    let result = fixture.backend.create_snapshot(prior.clone()).await;
    assert!(
        matches!(
            result,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ),
        "{result:?}"
    );
    assert_eq!(
        fixture
            .backend
            .recover_snapshot_create(prior)
            .await
            .unwrap(),
        BackendSnapshotRecovery::ReconciliationRequired
    );
    assert_requests(&fixture, &[]);

    let mut taken = template("ready");
    taken["description"] = json!("another capture");
    fixture.server.reply(Reply::json(200, taken));
    assert_eq!(
        fixture
            .backend
            .create_snapshot(capture_request())
            .await
            .unwrap(),
        BackendSnapshotCreateOutcome::DeliveryAmbiguous
    );
    assert_requests(&fixture, &[("GET", TEMPLATE)]);

    fixture.server.reply(Reply::error(503, "try_again"));
    let error = fixture
        .backend
        .create_snapshot(capture_request())
        .await
        .unwrap_err();
    assert_unavailable(&error);
    assert_requests(&fixture, &[("GET", TEMPLATE); 2]);
}

#[tokio::test]
async fn capture_returns_ambiguity_for_any_reply_without_the_expected_201_identity() {
    let fixture = Fixture::start().await;
    let mut replies = vec![
        Reply::json(200, template("ready")),
        Reply::json(202, template("saving")),
        Reply::error(400, "invalid_request"),
        Reply::error(402, "invalid_request"),
        Reply::error(409, "try_again"),
        Reply::error(409, "invalid_request"),
        Reply::error(502, "provisioning_failed"),
        Reply::raw(201, b"not JSON".to_vec()),
        Reply::disconnect(),
    ];
    for (field, value) in [
        ("name", json!("another-template")),
        ("scope", json!("system")),
        ("description", json!("another capture")),
        ("description", json!(OTHER_OPERATION)),
        ("revision", json!(2)),
        ("status", json!("unknown")),
    ] {
        let mut row = template("ready");
        row[field] = value;
        replies.push(Reply::json(201, row));
    }
    let count = replies.len();
    for (case, reply) in replies.into_iter().enumerate() {
        script_capture(&fixture, reply);
        let result = fixture.backend.create_snapshot(capture_request()).await;
        assert_eq!(
            result.unwrap(),
            BackendSnapshotCreateOutcome::DeliveryAmbiguous,
            "case {case}"
        );
    }
    assert_requests(
        &fixture,
        &[("GET", TEMPLATE), ("GET", SOURCE), ("POST", CAPTURE)].repeat(count),
    );
}

#[tokio::test]
async fn capture_returns_a_billing_refusal_for_an_empty_wallet_and_sends_nothing_more() {
    let fixture = Fixture::start().await;
    script_capture(&fixture, Reply::error(402, "insufficient_balance"));
    let result = fixture.backend.create_snapshot(capture_request()).await;
    assert_eq!(
        result.unwrap(),
        BackendSnapshotCreateOutcome::Refused(SnapshotCaptureRefusal::Billing {
            reason: BillingRefusalReason::BillingRequired,
        })
    );
    assert_requests(
        &fixture,
        &[("GET", TEMPLATE), ("GET", SOURCE), ("POST", CAPTURE)],
    );
}

fn script_capture(fixture: &Fixture, capture: Reply) {
    fixture.server.reply(Reply::error(404, "not_found"));
    fixture
        .server
        .reply(Reply::json(200, instance_for(INSTANCE_ID, &idle_body())));
    fixture.server.reply(capture);
}
