//! State and delivery evidence after the exec edge refuses a wake.

use std::time::Duration;

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    Error, SandboxImagePreparation, SandboxLifecycle, SandboxLifetime, SandboxProcesses,
    SandboxState,
};
use serde_json::json;

use super::{
    exec_tests::source,
    image_tests::ready_source,
    process_access_tests::read_request,
    support::{Action, Fault, Fixture, Reply, create_request, run_request},
};

const WAKE_ERRORS: [&str; 2] = ["wake_failed", "wake_timeout"];

#[tokio::test]
async fn exec_read_only_stops_on_wake_refusal() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for code in WAKE_ERRORS {
        refuse_wake(&fixture, code);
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
            "{code}: {result:?}"
        );
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 2]);
}

#[tokio::test]
async fn exec_image_preparation_stops_on_wake_refusal() {
    let (fixture, request) = ready_source().await;
    for code in WAKE_ERRORS {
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
        let result = fixture
            .backend
            .read_only_exec(read_request(&reference))
            .await;
        assert!(
            matches!(result, Err(ref error) if matches!(source(error), Some(Agent37AdapterError::ExecAmbiguous))),
            "{result:?}"
        );
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 4]);
}

fn refuse_wake(fixture: &Fixture, code: &str) {
    fixture.server.runtime_fault(
        Action::Controller,
        Fault::Reply(Reply::json(503, json!({"error": code}))),
    );
}
