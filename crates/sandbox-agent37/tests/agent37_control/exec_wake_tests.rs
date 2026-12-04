//! State and delivery evidence after the exec edge refuses a wake.

use std::time::Duration;

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    Error, ResourceKind, SandboxImagePreparation, SandboxLifecycle, SandboxLifetime,
    SandboxProcesses, SandboxState,
};
use serde_json::json;

use super::{
    exec_tests::source,
    image_tests::ready_source,
    process_access_tests::read_request,
    support::{Action, BACKEND_ID, Fault, Fixture, Reply, create_request, run_request},
};

const WAKE_ERRORS: [&str; 2] = ["wake_failed", "wake_timeout"];

#[tokio::test]
async fn exec_read_only_stops_on_wake_refusal() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (status, code, observed, expected) in [
        (503, "wake_failed", "failed", Some(SandboxState::Failed)),
        (503, "wake_timeout", "sleeping", Some(SandboxState::Paused)),
        (400, "invalid_request", "running", None),
    ] {
        fixture.server.status(reference.as_str(), "running");
        fixture.server.runtime_fault(
            Action::Controller,
            Fault::Status(observed, refusal(status, code)),
        );
        let before = fixture.server.requests().len();
        let result = fixture
            .backend
            .read_only_exec(read_request(&reference))
            .await;
        let observed = match &result {
            Err(Error::SandboxStateConflict { state }) => Some(*state),
            Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID => None,
            _ => panic!("{code}: {result:?}"),
        };
        assert_eq!(observed, expected, "{code}");
        assert_eq!(
            methods_after(&fixture, before),
            ["GET", "POST", "GET"],
            "{code}"
        );
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 3]);
}

#[tokio::test]
async fn exec_no_wake_cleanup_requires_a_fresh_running_read() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (fault, cleanup) in [
        (
            Fault::Status("sleeping", refusal(503, "wake_failed")),
            false,
        ),
        (Fault::Waking, true),
    ] {
        fixture.server.status(reference.as_str(), "running");
        fixture.server.runtime_fault(Action::Bootstrap, fault);
        let before = fixture.server.runtime_calls().len();
        let request_start = fixture.server.requests().len();
        let result = fixture
            .backend
            .read_only_exec(read_request(&reference))
            .await;
        assert!(
            matches!(
                result,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Paused
                })
            ),
            "{result:?}"
        );
        let expected = if cleanup {
            &[Action::Controller, Action::Bootstrap, Action::Abandon][..]
        } else {
            &[Action::Controller, Action::Bootstrap][..]
        };
        let calls = fixture.server.runtime_calls();
        assert_eq!(&calls[before..], expected);
        let expected = if cleanup {
            &["GET", "POST", "POST", "GET", "GET", "POST"][..]
        } else {
            &["GET", "POST", "POST", "GET", "GET"][..]
        };
        assert_eq!(methods_after(&fixture, request_start), expected);
    }
}

#[tokio::test]
async fn exec_wake_check_reports_deletion_before_launch() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for status in ["deleting", "deleted"] {
        fixture.server.status(reference.as_str(), "running");
        fixture.server.runtime_fault(
            Action::Controller,
            Fault::Status(status, refusal(400, "invalid_request")),
        );
        let result = fixture.backend.run_process(run_request(&reference)).await;
        let confirmed = matches!(
            (status, &result),
            (
                "deleting",
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Destroying
                })
            ) | (
                "deleted",
                Err(Error::NotFound {
                    resource: ResourceKind::Sandbox
                })
            )
        );
        assert!(confirmed, "{status}: {result:?}");
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 2]);
}

#[tokio::test]
async fn exec_image_preparation_stops_on_wake_refusal() {
    let (fixture, request) = ready_source().await;
    for code in WAKE_ERRORS {
        fixture
            .server
            .status(request.source_provider_ref.as_str(), "running");
        refuse_wake(&fixture, code);
        let result = fixture.backend.prepare_image(request.clone()).await;
        assert!(
            matches!(
                result,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Paused
                })
            ),
            "{code}: {result:?}"
        );
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 2]);
}

#[tokio::test]
async fn exec_one_shot_stops_on_wake_refusal() {
    let fixture = Fixture::start().await;
    let reference = fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        }))
        .await
        .unwrap()
        .provider_ref;
    for code in WAKE_ERRORS {
        fixture.server.status(reference.as_str(), "running");
        refuse_wake(&fixture, code);
        let result = fixture.backend.run_process(run_request(&reference)).await;
        assert!(
            matches!(
                result,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed
                })
            ),
            "{code}: {result:?}"
        );
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 2]);
}

#[tokio::test]
async fn exec_wake_refusal_preserves_an_earlier_uncertain_send() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for fault in [
        Fault::Reply(Reply::json(503, json!({"error": "wake_failed"}))),
        Fault::Waking,
    ] {
        fixture
            .server
            .runtime_fault(Action::Controller, Fault::Reply(Reply::close()));
        fixture.server.runtime_fault(Action::Controller, fault);
        let before = fixture.server.requests().len();
        let result = fixture
            .backend
            .read_only_exec(read_request(&reference))
            .await;
        assert!(
            matches!(result, Err(ref error) if matches!(source(error), Some(Agent37AdapterError::ExecAmbiguous))),
            "{result:?}"
        );
        assert_eq!(
            methods_after(&fixture, before),
            ["GET", "POST", "POST", "GET"]
        );
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 4]);
}

fn methods_after(fixture: &Fixture, start: usize) -> Vec<String> {
    fixture
        .server
        .requests()
        .into_iter()
        .skip(start)
        .map(|call| call.method)
        .collect()
}

fn refuse_wake(fixture: &Fixture, code: &str) {
    fixture.server.runtime_fault(
        Action::Controller,
        Fault::Status("sleeping", refusal(503, code)),
    );
}

pub(super) fn refusal(status: u16, code: &str) -> Reply {
    Reply::json(status, json!({"error": code}))
}
