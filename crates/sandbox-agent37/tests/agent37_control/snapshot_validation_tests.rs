//! Capture source, deadline, and correlation validation before mutation.

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    BackendInspectSnapshotRequest, BackendSnapshotCreateOutcome, Error, ProviderRef, ResourceKind,
    Result, SandboxConsumer, SandboxSnapshots, SandboxState, SnapshotState,
};
use serde_json::{Value, json};

use super::{
    create_tests::{assert_adapter_error, idle_body},
    snapshot_fixture::{
        CAPTURE, CORRELATION, SOURCE, TEMPLATE, capture_request, inspect_request, snapshot,
        template,
    },
    support::{
        CREATED, Fixture, INSTANCE_ID, Reply, assertions::assert_requests, config, instance_for,
    },
};

#[tokio::test]
async fn capture_checks_browser_consumer_deadline_and_provider_source_status() {
    let fixture = Fixture::with_config(config(), CREATED + 60).await;
    let mut browser = instance_for(INSTANCE_ID, &idle_body());
    browser["metadata"]["sandbox_consumer"] = json!("browser");
    script_source(&fixture, Reply::json(200, browser));
    let result = fixture.backend.create_snapshot(capture_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::RuntimeConsumerRequired {
                resource: ResourceKind::Snapshot,
                consumer: SandboxConsumer::Browser
            })
        ),
        "{result:?}"
    );

    let mut expired = one_shot_source("running");
    expired["created"] = json!(CREATED - 1);
    script_source(&fixture, Reply::json(200, expired));
    let result = fixture.backend.create_snapshot(capture_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Destroying
            })
        ),
        "{result:?}"
    );

    let mut starting = instance_for(INSTANCE_ID, &idle_body());
    starting["status"] = json!("starting");
    script_source(&fixture, Reply::json(200, starting));
    let result = fixture.backend.create_snapshot(capture_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Creating
            })
        ),
        "{result:?}"
    );

    script_source(&fixture, Reply::error(404, "not_found"));
    let result = fixture.backend.create_snapshot(capture_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::NotFound {
                resource: ResourceKind::Sandbox
            })
        ),
        "{result:?}"
    );
    assert_requests(&fixture, &[("GET", TEMPLATE), ("GET", SOURCE)].repeat(4));

    let fixture = Fixture::with_config(config(), CREATED + 59).await;
    let mut foreign = instance_for(INSTANCE_ID, &idle_body());
    foreign["metadata"] = Value::Null;
    foreign["status"] = json!("stopped");
    for source in [one_shot_source("sleeping"), foreign] {
        script_source(&fixture, Reply::json(200, source));
        fixture.server.reply(Reply::json(201, template("saving")));
        let result = fixture
            .backend
            .create_snapshot(capture_request())
            .await
            .unwrap();
        assert_eq!(
            result,
            BackendSnapshotCreateOutcome::Created(snapshot(SnapshotState::Creating))
        );
    }
    assert_requests(
        &fixture,
        &[("GET", TEMPLATE), ("GET", SOURCE), ("POST", CAPTURE)].repeat(2),
    );
}

#[tokio::test]
async fn capture_refuses_source_disk_drift_before_dispatch() {
    let fixture = Fixture::start().await;
    let mut source = instance_for(INSTANCE_ID, &idle_body());
    source["resources"]["disk"] = json!(6);
    script_source(&fixture, Reply::json(200, source));
    fixture.server.reply(Reply::json(201, template("saving")));

    let result = fixture.backend.create_snapshot(capture_request()).await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Failed
            })
        ),
        "{result:?}"
    );
    assert_requests(&fixture, &[("GET", TEMPLATE), ("GET", SOURCE)]);
}

#[tokio::test]
async fn invalid_snapshot_sources_and_correlations_fail_before_authenticated_access() {
    let fixture = Fixture::start().await;
    for source in ["", "box000000/"] {
        for result in validate_requests(&fixture, source, CORRELATION).await {
            assert_adapter_error(&result.unwrap_err(), |error| {
                matches!(error, Agent37AdapterError::InvalidInstanceId)
            });
        }
    }
    for correlation in [
        "",
        " leading",
        "trailing ",
        "bad\u{7f}name",
        &"é".repeat(129),
    ] {
        for result in validate_requests(&fixture, INSTANCE_ID, correlation).await {
            assert!(
                matches!(
                    result,
                    Err(Error::InvalidLength {
                        field: "correlation_name",
                        minimum: 1,
                        maximum: 256
                    })
                ),
                "{result:?}"
            );
        }
    }
    assert_requests(&fixture, &[]);
}

async fn validate_requests(fixture: &Fixture, source: &str, correlation: &str) -> [Result<()>; 4] {
    let mut create = capture_request();
    create.source_provider_ref = ProviderRef::new(source);
    create.correlation_name = correlation.to_owned();
    let inspect = BackendInspectSnapshotRequest {
        source_provider_ref: create.source_provider_ref.clone(),
        correlation_name: create.correlation_name.clone(),
        ..inspect_request()
    };
    let backend = &fixture.backend;
    [
        backend
            .snapshot_inventory(create.source_provider_ref.clone(), correlation.to_owned())
            .await
            .map(|_| ()),
        backend.create_snapshot(create.clone()).await.map(|_| ()),
        backend.recover_snapshot_create(create).await.map(|_| ()),
        backend.inspect_snapshot(inspect).await.map(|_| ()),
    ]
}

fn one_shot_source(status: &str) -> Value {
    let mut source = instance_for(INSTANCE_ID, &idle_body());
    source["status"] = json!(status);
    source["metadata"]["sandbox_lifetime"] = json!("one_shot");
    source["metadata"]["sandbox_one_shot_seconds"] = json!("60");
    source["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("sandbox_settings");
    source
}

fn script_source(fixture: &Fixture, source: Reply) {
    fixture.server.reply(Reply::error(404, "not_found"));
    fixture.server.reply(source);
}
