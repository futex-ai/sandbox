//! Pause fences its lifetime and disk, then confirms one unforced stop.

use std::time::Duration;

use sandbox_interface::{
    Error, ProviderRef, ResourceKind, SandboxResumableLifecycle, SandboxState,
};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    support::{
        fixture::Fixture,
        resumable_fixture::{assert_no_unsafe_requests, with_virtual_time},
        state::{CAPTURE_SOURCE, Override, STOP_ID},
        wire::Reply,
    },
};

#[tokio::test(start_paused = true)]
async fn pause_waits_for_its_stop_and_archival_without_sending_force() {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, idle_sandbox());
    {
        let mut state = fixture.state.lock().unwrap();
        state.resumable.stop_pending_reads = Some(1);
        state.resumable.archive_pending_reads = 1;
    }
    let backend = with_virtual_time(&fixture);
    let start = Instant::now();
    let paused = backend
        .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
        .await
        .unwrap();
    assert_eq!(paused.provider_ref.as_str(), CAPTURE_SOURCE);
    assert_eq!(paused.state, SandboxState::Paused);
    assert!(start.elapsed() >= Duration::from_secs(2));
    let first = fixture.captured();
    assert_eq!(first[0].method, "GET");
    assert_eq!(first[0].path, sandbox_path());
    assert_eq!(first[1].method, "POST");
    assert!(first[1].path.ends_with("/stop"));
    assert_eq!(first[1].body, json!({}));
    assert_eq!(
        first
            .iter()
            .filter(|call| call.path.ends_with(STOP_ID))
            .count(),
        3
    );
    assert_eq!(
        first
            .iter()
            .filter(|call| call.path == sandbox_path())
            .count(),
        4
    );

    let again = backend
        .pause_sandbox(paused.provider_ref.clone())
        .await
        .unwrap();
    assert_eq!(again, paused);
    let calls = fixture.captured();
    assert_eq!(calls.len(), first.len() + 1);
    assert_eq!(calls.last().unwrap().method, "GET");
    assert!(calls.iter().skip(2).all(|call| call.method == "GET"));
    assert_no_unsafe_requests(&calls);
}

#[tokio::test]
async fn pause_refuses_disabled_missing_or_expired_snapshots_before_stop() {
    let fixture = Fixture::start().await;
    for (field, value, expected) in [
        ("snapshots", json!(false), SandboxState::Failed),
        ("snapshots", Value::Null, SandboxState::Failed),
        (
            "dataExpiredAt",
            json!("2026-11-28T12:00:00Z"),
            SandboxState::Destroyed,
        ),
    ] {
        let mut row = idle_sandbox();
        row["state"] = json!("archived");
        row[field] = value.clone();
        put_sandbox(&fixture, row);
        let result = fixture
            .backend
            .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;
        assert!(
            matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
            "{field} = {value}: {result:?}"
        );
    }
    let calls = fixture.captured();
    assert_eq!(calls.len(), 3);
    assert!(
        calls
            .iter()
            .all(|call| call.method == "GET" && call.path == sandbox_path())
    );
    assert_no_unsafe_requests(&calls);
}

#[tokio::test]
async fn pause_refuses_a_forced_or_superseded_stop() {
    for (status, forced, expected) in [
        ("completed", true, SandboxState::Failed),
        ("superseded", false, SandboxState::Destroying),
    ] {
        let fixture = Fixture::start().await;
        put_sandbox(&fixture, idle_sandbox());
        fixture.state.lock().unwrap().overrides.push_back(Override {
            method: "GET".to_owned(),
            path: format!("{}/stops/{STOP_ID}", sandbox_path()),
            reply: Reply::json(
                200,
                json!({"ok":true,"type":"stop.status","id":CAPTURE_SOURCE,
                "stop":{"id":STOP_ID,"status":status,"forced":forced}}),
            ),
        });
        let result = fixture
            .backend
            .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;
        assert!(
            matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
            "{status}, forced={forced}: {result:?}"
        );
        let calls = fixture.captured();
        assert_eq!(calls.iter().filter(|call| call.method == "POST").count(), 1);
        assert_no_unsafe_requests(&calls);
    }
}

#[tokio::test(start_paused = true)]
async fn pause_returns_unavailable_when_the_stop_never_completes() {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, idle_sandbox());
    let start = Instant::now();
    let result = with_virtual_time(&fixture)
        .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
        .await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "boat")
    );
    let calls = fixture.captured();
    let elapsed = start.elapsed();
    assert!(
        (Duration::from_secs(60)..Duration::from_secs(61)).contains(&elapsed),
        "{elapsed:?}"
    );
    let polls = calls
        .iter()
        .filter(|call| call.path.ends_with(STOP_ID))
        .count();
    assert!((59..=60).contains(&polls), "{polls} stop polls");
    assert_eq!(calls.iter().filter(|call| call.method == "POST").count(), 1);
    assert_no_unsafe_requests(&calls);
}

#[tokio::test]
async fn pause_and_resume_keep_a_missing_sandbox_typed() {
    let fixture = Fixture::start().await;
    let missing = ProviderRef::new("bx_33333333");
    for result in [
        fixture.backend.pause_sandbox(missing.clone()).await,
        fixture.backend.resume_sandbox(missing).await,
    ] {
        assert!(
            matches!(
                result,
                Err(Error::NotFound {
                    resource: ResourceKind::Sandbox
                })
            ),
            "{result:?}"
        );
    }
    let calls = fixture.captured();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|call| call.method == "GET"));
}
