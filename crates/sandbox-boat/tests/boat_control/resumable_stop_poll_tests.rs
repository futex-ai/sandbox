//! Pause confirmation when Boat omits or delays a stop record.

use sandbox_interface::{
    Error, ProviderRef, ResourceKind, SandboxResumableLifecycle, SandboxState,
};
use serde_json::{Value, json};

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox, sandbox_path},
    support::{
        fixture::Fixture,
        resumable_fixture::{archived_sandbox, assert_no_unsafe_requests, with_virtual_time},
        state::{CAPTURE_SOURCE, Override, STOP_ID, error},
        wire::Reply,
    },
};

#[tokio::test(start_paused = true)]
async fn pause_accepts_an_archive_without_an_identified_stop() {
    for stop in [Value::Null, json!({"status":"superseded","forced":false})] {
        let fixture = Fixture::start().await;
        let mut row = archived_sandbox();
        row["stop"] = stop.clone();
        put_sandbox(&fixture, row);

        let paused = with_virtual_time(&fixture)
            .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;

        assert!(
            matches!(paused, Ok(ref sandbox) if sandbox.state == SandboxState::Paused && sandbox.provider_ref.as_str() == CAPTURE_SOURCE),
            "stop: {stop}, result: {paused:?}"
        );
        assert_requests(&fixture, &[("GET", &sandbox_path())]);
    }
}

#[tokio::test(start_paused = true)]
async fn pause_waits_for_a_deadline_archive_without_a_stop_record() {
    let fixture = Fixture::start().await;
    let mut row = idle_sandbox();
    row["state"] = json!("archiving");
    put_sandbox(&fixture, row);
    fixture
        .state
        .lock()
        .unwrap()
        .resumable
        .deadline_archive_pending_reads = Some(2);

    let paused = with_virtual_time(&fixture)
        .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
        .await
        .unwrap();

    assert_eq!(paused.state, SandboxState::Paused);
    assert_eq!(paused.provider_ref.as_str(), CAPTURE_SOURCE);
    assert_requests(&fixture, &[("GET", sandbox_path().as_str()); 3]);
}

#[tokio::test(start_paused = true)]
async fn pause_accepts_a_matching_summary_when_the_stop_record_is_missing_or_pending() {
    let pending = Reply::json(
        200,
        json!({"ok":true,"type":"stop.status","id":CAPTURE_SOURCE,
        "stop":{"id":STOP_ID,"status":"pending","forced":false}}),
    );
    for reply in [error(404, "not_found"), pending] {
        let fixture = Fixture::start().await;
        let mut row = archived_sandbox();
        row["stop"]["id"] = json!(STOP_ID);
        put_sandbox(&fixture, row);
        report_archiving_on_first_read(&fixture);
        override_get(&fixture, stop_path(), reply);

        let paused = with_virtual_time(&fixture)
            .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await
            .unwrap();

        assert_eq!(paused.state, SandboxState::Paused);
        assert_eq!(paused.provider_ref.as_str(), CAPTURE_SOURCE);
        assert_requests(
            &fixture,
            &[
                ("GET", &sandbox_path()),
                ("GET", &stop_path()),
                ("GET", &sandbox_path()),
            ],
        );
    }
}

#[tokio::test(start_paused = true)]
async fn pause_times_out_without_a_matching_unforced_stop() {
    for stop in [
        json!({"status":"completed","forced":false}),
        json!({"id":"stop_aaaaaaaaaaaaaaaa","status":"superseded","forced":false}),
        json!({"id":STOP_ID,"status":"completed"}),
    ] {
        let fixture = Fixture::start().await;
        let mut row = archived_sandbox();
        row["stop"] = stop.clone();
        put_sandbox(&fixture, row);
        report_archiving_on_first_read(&fixture);

        let result = with_virtual_time(&fixture)
            .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;

        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "boat"),
            "stop: {stop}, result: {result:?}"
        );
        let calls = fixture.captured();
        let polls = calls.iter().filter(|call| call.path == stop_path()).count();
        assert!((59..=60).contains(&polls), "{stop}: {polls} stop polls");
        assert!(calls.iter().all(|call| call.method == "GET"));
        assert_no_unsafe_requests(&calls);
    }
}

#[tokio::test(start_paused = true)]
async fn pause_reads_the_sandbox_after_the_stop_record_and_sandbox_disappear() {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, idle_sandbox());
    fixture
        .state
        .lock()
        .unwrap()
        .resumable
        .delete_sandbox_on_stop_read = true;

    let result = with_virtual_time(&fixture)
        .pause_sandbox(ProviderRef::new(CAPTURE_SOURCE))
        .await;

    assert!(
        matches!(
            result,
            Err(Error::NotFound {
                resource: ResourceKind::Sandbox
            })
        ),
        "{result:?}"
    );
    assert_requests(
        &fixture,
        &[
            ("GET", &sandbox_path()),
            ("POST", &format!("{}/stop", sandbox_path())),
            ("GET", &stop_path()),
            ("GET", &sandbox_path()),
        ],
    );
}

fn report_archiving_on_first_read(fixture: &Fixture) {
    let mut row = idle_sandbox();
    row["state"] = json!("archiving");
    row["stop"] = json!({"id":STOP_ID,"status":"pending","forced":false});
    override_get(
        fixture,
        sandbox_path(),
        Reply::json(200, json!({"ok":true,"type":"sandbox.info","sandbox":row})),
    );
}

fn override_get(fixture: &Fixture, path: String, reply: Reply) {
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "GET".to_owned(),
        path,
        reply,
    });
}

fn stop_path() -> String {
    format!("{}/stops/{STOP_ID}", sandbox_path())
}

fn assert_requests(fixture: &Fixture, expected: &[(&str, &str)]) {
    let calls = fixture.captured();
    let actual = calls
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    assert_no_unsafe_requests(&calls);
}
