//! Resume completion, bounded polling, and one-shot read-only paths.

use std::time::Duration;

use sandbox_interface::{Error, ProviderRef, SandboxResumableLifecycle, SandboxState};
use serde_json::json;
use tokio::time::Instant;

use super::{
    access_gate_tests::{put_sandbox, sandbox_path},
    support::{
        fixture::Fixture,
        resumable_fixture::{
            IDLE_TTL, archived_sandbox, assert_no_unsafe_requests, with_virtual_time,
        },
        resumable_routes::Resume,
        state::{CAPTURE_SOURCE, sandbox},
    },
};

#[tokio::test(start_paused = true)]
async fn resume_checks_ready_after_http_200_or_an_async_start() {
    for (mode, polls) in [(None, 1), (Some(Resume::PendingReads(1)), 2)] {
        let fixture = Fixture::start().await;
        put_sandbox(&fixture, archived_sandbox());
        fixture.state.lock().unwrap().resumable.resume = mode;
        let backend = with_virtual_time(&fixture);
        let start = Instant::now();
        let resumed = backend
            .resume_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await
            .unwrap();
        assert_eq!(resumed.provider_ref.as_str(), CAPTURE_SOURCE);
        assert_eq!(resumed.state, SandboxState::Ready);
        let expected_wait = Duration::from_secs((polls - 1) as u64);
        let elapsed = start.elapsed();
        assert!(
            (expected_wait..expected_wait + Duration::from_secs(1)).contains(&elapsed),
            "{elapsed:?}"
        );
        let calls = fixture.captured();
        assert_eq!(calls.len(), 3 + polls);
        assert_eq!(calls[0].method, "GET");
        assert_eq!(calls[0].path, sandbox_path());
        assert_eq!(calls[1].method, "GET");
        assert_eq!(calls[1].path, sandbox_path());
        assert_eq!(calls[2].method, "POST");
        assert_eq!(calls[2].path, format!("{}/resume", sandbox_path()));
        assert_eq!(calls[2].body, json!({"noEnv":true,"ttlSeconds":IDLE_TTL}));
        assert!(
            calls[3..]
                .iter()
                .all(|call| call.method == "GET" && call.path == sandbox_path())
        );
        assert_no_unsafe_requests(&calls);
    }
}

#[tokio::test(start_paused = true)]
async fn resume_returns_unavailable_when_boat_never_becomes_ready() {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, archived_sandbox());
    fixture.state.lock().unwrap().resumable.resume = Some(Resume::Stalled);
    let start = Instant::now();
    let result = with_virtual_time(&fixture)
        .resume_sandbox(ProviderRef::new(CAPTURE_SOURCE))
        .await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "boat")
    );
    let elapsed = start.elapsed();
    assert!(
        (Duration::from_secs(120)..Duration::from_secs(121)).contains(&elapsed),
        "{elapsed:?}"
    );
    let calls = fixture.captured();
    let polls = calls[3..]
        .iter()
        .filter(|call| call.method == "GET")
        .count();
    assert!((119..=120).contains(&polls), "{polls} resume polls");
    assert_eq!(calls.iter().filter(|call| call.method == "POST").count(), 1);
    assert_no_unsafe_requests(&calls);
}

#[tokio::test]
async fn one_shot_unknown_and_malformed_lifetimes_only_use_one_read_per_call() {
    let fixture = Fixture::start().await;
    for (labels, snapshots) in [
        (
            json!({"sandbox.lifetime":"one_shot","sandbox.ttl":"21600"}),
            false,
        ),
        (json!({"sandbox.lifetime":"unknown"}), true),
        (
            json!({"sandbox.lifetime":"idle_auto_pause","sandbox.ttl":"900"}),
            true,
        ),
        (
            json!({"sandbox.lifetime":"one_shot","sandbox.ttl":"oops"}),
            false,
        ),
        (json!({}), false),
    ] {
        let mut row = sandbox(CAPTURE_SOURCE, labels.clone(), snapshots);
        put_sandbox(&fixture, row.clone());
        let id = ProviderRef::new(CAPTURE_SOURCE);
        let resumed = fixture.backend.resume_sandbox(id.clone()).await;
        assert!(
            matches!(resumed, Ok(ref sandbox) if sandbox.state == SandboxState::Ready && sandbox.provider_ref == id),
            "{labels}: {resumed:?}"
        );
        let paused = fixture.backend.pause_sandbox(id.clone()).await;
        assert!(
            matches!(paused, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "boat"),
            "{labels}: {paused:?}"
        );
        row["state"] = json!("archived");
        put_sandbox(&fixture, row);
        let resumed = fixture.backend.resume_sandbox(id).await;
        assert!(
            matches!(
                resumed,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Destroyed
                })
            ),
            "{labels}: {resumed:?}"
        );
    }
    let calls = fixture.captured();
    assert_eq!(calls.len(), 15);
    assert!(
        calls
            .iter()
            .all(|call| call.method == "GET" && call.path == sandbox_path())
    );
    assert_no_unsafe_requests(&calls);
}
