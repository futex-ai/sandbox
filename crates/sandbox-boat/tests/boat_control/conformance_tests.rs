//! Shared supported probes use production HTTP and a caller-owned capture source.

use std::time::Duration;

use sandbox_interface::{
    Error, ProviderRef, SandboxLifetime, SnapshotState,
    conformance::{exercise_lifecycle, exercise_one_shot_lifetime, exercise_snapshots},
    exercise_port_ingress,
};
use serde_json::{Value, json};
use url::Url;

use super::{
    ingress_tests::assert_unavailable,
    support::{fixture::Fixture, state::CAPTURE_SOURCE, wire::CapturedRequest},
};

#[tokio::test]
async fn supported_conformance_probes_preserve_identity_cleanup_and_source_ownership() {
    let fixture = Fixture::start().await;
    exercise_lifecycle(
        &fixture.backend,
        "general",
        SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(21_600),
        },
    )
    .await
    .unwrap();
    exercise_one_shot_lifetime(&fixture.backend, "general")
        .await
        .unwrap();
    exercise_snapshots(&fixture.backend, ProviderRef::new(CAPTURE_SOURCE))
        .await
        .unwrap();
    let state = fixture.state.lock().unwrap();
    assert_eq!(
        state
            .sandboxes
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [CAPTURE_SOURCE]
    );
    assert_eq!(state.snapshots.len(), 0);
    assert_eq!(
        state
            .requests
            .iter()
            .filter(|call| call.method == "POST" && call.path == "/api/v1/sandboxes")
            .count(),
        2
    );
    assert_eq!(
        state
            .requests
            .iter()
            .filter(|call| call.method == "POST" && call.path == "/api/v1/saved-snapshots")
            .count(),
        1
    );
}

#[tokio::test]
async fn failed_capture_keeps_known_identity_for_cleanup_and_never_reports_success() {
    let fixture = Fixture::start().await;
    fixture.state.lock().unwrap().snapshot_status = "failed".to_owned();
    let result = exercise_snapshots(&fixture.backend, ProviderRef::new(CAPTURE_SOURCE)).await;
    let state = fixture.state.lock().unwrap();
    assert_eq!(
        state.snapshots.len(),
        0,
        "a failed named capture must still be deleted"
    );
    assert!(matches!(
        result,
        Err(Error::SnapshotStateConflict {
            state: SnapshotState::Failed
        })
    ));
    assert!(state.sandboxes.contains_key(CAPTURE_SOURCE));
    assert_eq!(
        state
            .requests
            .iter()
            .filter(
                |call| call.method == "DELETE" && call.path.starts_with("/api/v1/saved-snapshots/")
            )
            .count(),
        1
    );
}

#[tokio::test]
async fn ingress_probe_hosts_port_4173_and_deletes_its_sandbox() {
    let fixture = Fixture::start().await;
    fixture.state.lock().unwrap().on_sandbox_read = Some(seed_ingress_lifetime);

    exercise_ingress(&fixture).await.unwrap();

    let access = probe_access_requests(&fixture);
    let [read, refresh, host] = access.as_slice() else {
        panic!("expected one sandbox read, TTL refresh, and host request");
    };
    assert_eq!(refresh.method, "PATCH");
    assert_eq!(refresh.path, read.path);
    assert_eq!(host.method, "POST");
    assert_eq!(host.path, format!("{}/host", read.path));
    assert_eq!(
        host.body,
        json!({"port":4173,"public":false,"localhost":false})
    );
}

#[tokio::test]
async fn ingress_probe_cleans_up_after_ingress_fails() {
    let fixture = Fixture::start().await;
    fixture.state.lock().unwrap().on_sandbox_read = Some(|sandbox| {
        seed_ingress_lifetime(sandbox);
        sandbox["subdomain"] = Value::Null;
    });

    let error = exercise_ingress(&fixture).await.unwrap_err();
    assert_unavailable(error, "ingress probe");

    let access = probe_access_requests(&fixture);
    let [read, refresh] = access.as_slice() else {
        panic!("expected one sandbox read and TTL refresh");
    };
    assert_eq!(refresh.method, "PATCH");
    assert_eq!(refresh.path, read.path);
}

async fn exercise_ingress(fixture: &Fixture) -> sandbox_interface::Result<()> {
    exercise_port_ingress(
        &fixture.backend,
        &fixture.backend,
        "general",
        SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        },
    )
    .await
}

/// The fixture reports a resumable sandbox only after create recovery.
fn seed_ingress_lifetime(sandbox: &mut Value) {
    let labels = sandbox["labels"].as_object_mut().unwrap();
    labels.insert("sandbox.lifetime".to_owned(), json!("idle_auto_pause"));
    labels.remove("sandbox.ttl");
    sandbox["snapshots"] = json!(true);
    sandbox["subdomain"] = json!("probe-box");
}

fn probe_access_requests(fixture: &Fixture) -> Vec<CapturedRequest> {
    let state = fixture.state.lock().unwrap();
    assert_eq!(
        state
            .sandboxes
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [CAPTURE_SOURCE]
    );
    let [create, recover, access @ .., delete] = state.requests.as_slice() else {
        panic!("expected probe create, recovery, access, and delete");
    };
    assert_eq!(create.method, "POST");
    assert_eq!(create.path, "/api/v1/sandboxes");
    assert_eq!(recover.method, "GET");
    let recovery_url = Url::parse(&format!("{}{}", fixture.origin, recover.path)).unwrap();
    let operation = create.body["labels"]["sandbox.operation"].as_str().unwrap();
    assert_eq!(recovery_url.path(), create.path);
    assert_eq!(
        recovery_url
            .query_pairs()
            .filter_map(|(name, value)| (name == "label").then_some(value))
            .collect::<Vec<_>>(),
        [format!("sandbox.operation={operation}")]
    );
    let read = access.first().expect("expected probe sandbox read");
    assert_eq!(read.method, "GET");
    assert_eq!(delete.method, "DELETE");
    assert_eq!(delete.path, read.path);
    access.to_vec()
}
