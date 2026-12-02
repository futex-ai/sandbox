//! Runtime bootstrap refusals and the original one-shot deadline fence.

use std::time::Duration;

use futures_util::StreamExt;
use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    Error, ProcessStreamEvent, ProcessStreamOutcome, SandboxLifecycle, SandboxLifetime,
    SandboxProcesses, SandboxState,
};
use serde_json::json;

use super::{
    exec_tests::source,
    support::{
        Action, CREATED, Fault, Fixture, Reply, config, create_request, run_request, stream_request,
    },
};

#[tokio::test]
async fn reports_bootstrap_refusals_before_upload_or_launch() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (action, exit) in [
        (Action::Controller, 60),
        (Action::Bootstrap, 61),
        (Action::Bootstrap, 62),
        (Action::Bootstrap, 63),
    ] {
        fixture.server.runtime_fault(
            action,
            Fault::Reply(Reply::json(
                200,
                json!({
                    "exit_code":exit,"stdout":"","stderr":"","truncated":false
                }),
            )),
        );
        let error = fixture
            .backend
            .run_process(run_request(&reference))
            .await
            .unwrap_err();
        let code = match source(&error) {
            Some(Agent37AdapterError::RuntimeDefaultAccount) => 60,
            Some(Agent37AdapterError::RuntimeAccountPrivileges) => 61,
            Some(Agent37AdapterError::RuntimeListener) => 62,
            Some(Agent37AdapterError::RuntimeSelfCheck) => 63,
            _ => 0,
        };
        assert_eq!(code, exit);
    }
    let actions: Vec<_> = fixture
        .server
        .runtime_actions()
        .into_iter()
        .filter(|action| *action != Action::Controller)
        .collect();
    assert_eq!(actions, [Action::Abandon; 3]);
}

#[tokio::test]
async fn fences_one_shot_runtime_at_its_original_deadline() {
    let fixture = Fixture::with_config(config(), CREATED).await;
    let reference = fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        }))
        .await
        .unwrap()
        .provider_ref;
    let accepted = fixture
        .backend
        .stream_process(stream_request(&reference))
        .await
        .unwrap();
    let calls = fixture.server.runtime_calls();
    fixture.set_time(CREATED + 60);
    let events: Vec<_> = accepted.collect().await;
    assert_eq!(
        events,
        [ProcessStreamEvent::Outcome(
            ProcessStreamOutcome::DeadlineExpired
        )]
    );
    let result = fixture.backend.run_process(run_request(&reference)).await;
    assert!(matches!(
        result,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Destroying
        })
    ));
    assert_eq!(fixture.server.runtime_calls(), calls);
}
