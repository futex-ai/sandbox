//! Exec naming, response bounds, refusal mapping, and private wire data.

use std::{collections::BTreeSet, time::Duration};

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    BillingRefusalReason, Error, ResourceKind, SandboxProcesses, SandboxStartRefusal,
};
use serde_json::json;

use super::support::{
    API_KEY, Action, BACKEND_ID, Fault, Fixture, Reply, manual_time, run_request, stream_request,
};

fn flat(status: u16, code: &str) -> Reply {
    Reply::json(
        status,
        json!({"error":code, "message":API_KEY, "detail":"/private-reply"}),
    )
}

#[tokio::test]
async fn replays_identical_named_bodies_after_loss_504_and_safe_refusals() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (status, code) in [
        (503, "try_again"),
        (503, "wake_failed"),
        (503, "wake_timeout"),
    ] {
        fixture
            .server
            .runtime_fault(Action::Controller, Fault::Reply(flat(status, code)));
    }
    fixture
        .server
        .runtime_fault(Action::Controller, Fault::Waking);
    fixture
        .server
        .runtime_fault(Action::Bootstrap, Fault::LostResult);
    fixture
        .server
        .runtime_fault(Action::Launch, Fault::GatewayTimeout);

    let output = fixture
        .backend
        .run_process(run_request(&reference))
        .await
        .unwrap();
    assert_eq!(output.exit_code, Some(0));
    let mut named = std::collections::BTreeMap::new();
    for request in fixture
        .server
        .requests()
        .into_iter()
        .filter(|call| call.path.ends_with("/exec"))
    {
        let name = request.body["name"].as_str().unwrap().to_owned();
        named
            .entry(name)
            .or_insert_with(Vec::new)
            .push(request.raw_body);
    }
    for attempts in named.values() {
        assert!(attempts.iter().all(|body| body == &attempts[0]));
    }
    let mut duplicates: Vec<_> = named
        .values()
        .map(Vec::len)
        .filter(|&count| count > 1)
        .collect();
    duplicates.sort_unstable();
    assert_eq!(duplicates, [2, 2, 5]);
    let steps = fixture.server.runtime_actions();
    assert_eq!(
        steps
            .iter()
            .filter(|&&action| action == Action::Launch)
            .count(),
        1
    );
    assert_eq!(
        steps
            .iter()
            .filter(|&&action| action == Action::Bootstrap)
            .count(),
        1
    );
    assert_eq!(steps.last(), Some(&Action::Abandon));

    let first = fixture.server.runtime_calls().len();
    fixture.server.runtime_fault(
        Action::Controller,
        Fault::Reply(Reply::json(503, json!(["wake_failed"]))),
    );
    let result = fixture.backend.run_process(run_request(&reference)).await;
    assert!(
        matches!(&result, Err(Error::BackendUnavailable { backend_id }) if backend_id == BACKEND_ID),
        "{result:?}"
    );
    assert_eq!(
        &fixture.server.runtime_calls()[first..],
        [Action::Controller]
    );
}

#[tokio::test]
async fn stops_ambiguous_resend_at_first_send_cutoff() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        fixture
            .server
            .runtime_fault(Action::Controller, Fault::Repeat(flat(504, "try_again")));
        let result =
            fixture
                .backend
                .stream_process(sandbox_interface::BackendStreamProcessRequest {
                    deadline: Duration::from_secs(600),
                    ..stream_request(&reference)
                });
        let tick = async {
            fixture.server.wait_action(Action::Controller, 1).await;
            tokio::time::advance(Duration::from_secs(300)).await;
        };
        let (result, ()) = tokio::join!(result, tick);
        let error = result.err().unwrap();
        assert!(matches!(
            source(&error),
            Some(Agent37AdapterError::ExecAmbiguous)
        ));
        assert_eq!(fixture.server.runtime_calls(), [Action::Controller]);
    })
    .await;
}

#[tokio::test]
async fn refuses_incomplete_results_and_maps_exact_edge_codes() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for (reply, expected) in [
        (
            Reply::json(
                200,
                json!({"exit_code":0, "stdout":"{}","stderr":"","truncated":true}),
            ),
            "truncated",
        ),
        (flat(401, "invalid_api_key"), "auth"),
        (flat(403, "ip_not_allowed"), "auth"),
        (flat(402, "instance_suspended"), "billing"),
        (flat(404, "not_found"), "missing"),
    ] {
        fixture
            .server
            .runtime_fault(Action::Controller, Fault::Reply(reply));
        let error = fixture
            .backend
            .run_process(run_request(&reference))
            .await
            .unwrap_err();
        let observed = match &error {
            Error::NotFound {
                resource: ResourceKind::Sandbox,
            } => "missing",
            Error::SandboxStartRefused {
                refusal:
                    SandboxStartRefusal::Billing {
                        reason: BillingRefusalReason::BillingRequired,
                    },
                ..
            } => "billing",
            _ => match source(&error) {
                Some(Agent37AdapterError::TruncatedExecReply) => "truncated",
                Some(Agent37AdapterError::Unauthorized) => "auth",
                _ => "unexpected",
            },
        };
        assert_eq!(observed, expected);
        let diagnostics = format!("{error:?} {error:#?} {error}");
        assert!(!diagnostics.contains(API_KEY));
        assert!(!diagnostics.contains("/private-reply"));
    }
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller; 5]);
}

#[tokio::test]
async fn chunks_a_large_manifest_under_command_bound_without_plaintext() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let mut request = run_request(&reference);
    let sensitive = [
        "argument-private-'",
        "/runtime/private-cwd",
        "VARIABLE_PRIVATE",
        "value-private",
        "/private-executable",
    ];
    request.command = sensitive[4].to_owned();
    request.args = vec![
        sensitive[0].to_owned(),
        "a".repeat(63 * 1024),
        "b".repeat(63 * 1024),
    ];
    request.cwd = Some(sensitive[1].to_owned());
    request
        .envs
        .insert(sensitive[2].to_owned(), sensitive[3].to_owned());
    let debug = format!("{request:?} {request:#?}");
    assert!(sensitive.iter().all(|secret| !debug.contains(secret)));
    let output = fixture.backend.run_process(request).await.unwrap();
    assert_eq!(output.exit_code, Some(0));
    let mut names = BTreeSet::new();
    for request in fixture
        .server
        .requests()
        .into_iter()
        .filter(|call| call.path.ends_with("/exec"))
    {
        let command = request.body["command"].as_str().unwrap();
        assert!(command.len() <= 96 * 1024);
        assert!(sensitive.iter().all(|secret| !command.contains(secret)));
        assert!(names.insert(request.body["name"].as_str().unwrap().to_owned()));
    }
    assert!(
        fixture
            .server
            .runtime_actions()
            .iter()
            .filter(|&&action| action == Action::Upload)
            .count()
            > 2
    );
    let manifest = fixture.server.manifests().pop().unwrap();
    assert_eq!(manifest["args"][4], sensitive[1]);
    assert_eq!(manifest["args"][5], sensitive[4]);
    assert_eq!(manifest["args"][6], sensitive[0]);
    assert_eq!(manifest["envs"][sensitive[2]], sensitive[3]);
}

pub(super) fn source(error: &Error) -> Option<&Agent37AdapterError> {
    match error {
        Error::Internal(internal) => internal.source_ref().downcast_ref(),
        _ => None,
    }
}
