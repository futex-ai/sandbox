//! Stop identity learned from Boat's sandbox summaries during pause.

use std::ops::RangeInclusive;

use sandbox_interface::{Error, ProviderRef, SandboxResumableLifecycle, SandboxState};
use serde_json::{Value, json};

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    support::{
        fixture::Fixture,
        resumable_fixture::{archived_sandbox, assert_no_unsafe_requests, with_virtual_time},
        state::{CAPTURE_SOURCE, Override, STOP_ID},
        wire::{CapturedRequest, Reply},
    },
};

const OTHER_STOP_ID: &str = "stop_aaaaaaaaaaaaaaaa";

#[tokio::test(start_paused = true)]
async fn pause_polls_the_stop_identified_in_a_later_summary() {
    for (status, record_visible) in [("pending", true), ("failing", true), ("pending", false)] {
        let fixture = without_operation(Value::Null, Value::Null).await;
        report_stop_in_progress(&fixture, status);
        if record_visible {
            report_completed_record(&fixture);
        }

        let result = with_virtual_time(&fixture)
            .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;

        assert_eq!(
            result
                .as_ref()
                .ok()
                .map(|sandbox| (sandbox.provider_ref.as_str(), sandbox.state)),
            record_visible.then_some((CAPTURE_SOURCE, SandboxState::Paused)),
            "{status}, record visible: {record_visible}, result: {result:?}"
        );
        assert_eq!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "boat"),
            !record_visible,
            "{status}: {result:?}"
        );
        let calls = fixture.captured();
        let routes = routes(&calls);
        assert!(
            routes.starts_with(&[
                ("GET", &sandbox_path()),
                ("POST", &stop_path()),
                ("GET", &sandbox_path()),
                ("GET", &record_path()),
                ("GET", &sandbox_path()),
            ]),
            "{status}: {routes:?}"
        );
        assert_stop_polls(&calls, if record_visible { 1..=1 } else { 59..=60 });
    }
}

#[tokio::test(start_paused = true)]
async fn pause_reads_the_record_for_a_completed_summary_first_seen_archived() {
    let fixture = without_operation(Value::Null, json!({"id":STOP_ID,"status":"completed"})).await;
    report_completed_record(&fixture);

    let paused = with_virtual_time(&fixture)
        .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
        .await
        .unwrap();

    assert_eq!(paused.state, SandboxState::Paused);
    assert_eq!(paused.provider_ref.as_str(), CAPTURE_SOURCE);
    let calls = fixture.captured();
    assert_eq!(
        routes(&calls),
        [
            ("GET", sandbox_path().as_str()),
            ("POST", stop_path().as_str()),
            ("GET", sandbox_path().as_str()),
            ("GET", record_path().as_str()),
            ("GET", sandbox_path().as_str()),
        ]
    );
    assert_no_unsafe_requests(&calls);
}

#[tokio::test(start_paused = true)]
async fn pause_ignores_stale_stop_summaries_from_a_running_sandbox() {
    for status in ["completed", "superseded"] {
        let stale = json!({"id":OTHER_STOP_ID,"status":status,"forced":false});
        let fixture = without_operation(stale, Value::Null).await;

        let paused = with_virtual_time(&fixture)
            .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;

        assert!(
            matches!(&paused, Ok(sandbox) if sandbox.state == SandboxState::Paused && sandbox.provider_ref.as_str() == CAPTURE_SOURCE),
            "{status}: {paused:?}"
        );
        let calls = fixture.captured();
        assert_eq!(
            routes(&calls),
            [
                ("GET", sandbox_path().as_str()),
                ("POST", stop_path().as_str()),
                ("GET", sandbox_path().as_str()),
            ]
        );
        assert_no_unsafe_requests(&calls);
    }
}

#[tokio::test(start_paused = true)]
async fn pause_rejects_a_completed_record_when_the_summary_id_conflicts() {
    let fixture = Fixture::start().await;
    let mut archived = archived_sandbox();
    archived["stop"]["id"] = json!(OTHER_STOP_ID);
    put_sandbox(&fixture, archived);
    report_stop_in_progress(&fixture, "pending");
    report_completed_record(&fixture);

    let result = with_virtual_time(&fixture)
        .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
        .await;

    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "boat"),
        "{result:?}"
    );
    let calls = fixture.captured();
    assert!(calls.iter().all(|call| call.method == "GET"));
    assert_stop_polls(&calls, 59..=60);
}

async fn without_operation(initial_stop: Value, archived_stop: Value) -> Fixture {
    let fixture = Fixture::start().await;
    let mut archived = archived_sandbox();
    archived["stop"] = archived_stop;
    put_sandbox(&fixture, archived);
    let mut running = idle_sandbox();
    running["state"] = json!("running");
    running["stop"] = initial_stop;
    report_sandbox(&fixture, &running);
    running["state"] = json!("archiving");
    override_reply(
        &fixture,
        "POST",
        stop_path(),
        Reply::json(
            202,
            json!({"ok":true,"type":"sandbox.stopping","id":CAPTURE_SOURCE,
            "status":"archiving","sandbox":running,"forced":false}),
        ),
    );
    fixture
}

fn report_stop_in_progress(fixture: &Fixture, status: &str) {
    let mut archiving = idle_sandbox();
    archiving["state"] = json!("archiving");
    archiving["stop"] = json!({"id":STOP_ID,"status":status,"forced":false});
    report_sandbox(fixture, &archiving);
}

fn report_sandbox(fixture: &Fixture, row: &Value) {
    override_reply(
        fixture,
        "GET",
        sandbox_path(),
        Reply::json(200, json!({"ok":true,"type":"sandbox.info","sandbox":row})),
    );
}

fn report_completed_record(fixture: &Fixture) {
    override_reply(
        fixture,
        "GET",
        record_path(),
        Reply::json(
            200,
            json!({"ok":true,"type":"stop.status","id":CAPTURE_SOURCE,
            "stop":{"id":STOP_ID,"status":"completed","forced":false}}),
        ),
    );
}

fn override_reply(fixture: &Fixture, method: &str, path: String, reply: Reply) {
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: method.to_owned(),
        path,
        reply,
    });
}

fn stop_path() -> String {
    format!("{}/stop", sandbox_path())
}

fn record_path() -> String {
    format!("{}/stops/{STOP_ID}", sandbox_path())
}

fn routes(calls: &[CapturedRequest]) -> Vec<(&str, &str)> {
    calls
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect()
}

fn assert_stop_polls(calls: &[CapturedRequest], expected: RangeInclusive<usize>) {
    let path = record_path();
    let polls = calls.iter().filter(|call| call.path == path).count();
    assert!(expected.contains(&polls), "{polls} stop polls");
    assert_no_unsafe_requests(calls);
}
