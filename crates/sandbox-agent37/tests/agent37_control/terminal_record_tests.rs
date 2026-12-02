//! Exact identity records, typed absence, and boot and capture states.

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    BillingRefusalReason, Error, ProviderRef, ResourceKind, SandboxStartRefusal, SandboxTerminals,
    TerminalState,
};
use serde_json::json;

use super::{
    exec_tests::source,
    support::{
        Action, BACKEND_ID, Fault, Reply, TerminalAction,
        terminal_fixture::{
            self as terminal, SCHEMA, actions, output_request, result, sandbox, update,
        },
    },
};

#[tokio::test]
async fn terminal_identity_refuses_invalid_or_conflicting_records() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    let record = update(&fixture.server, request.terminal_id, |terminal| {
        let mut record = terminal.record.clone();
        record["state"] = json!("ready");
        record
    });
    let positional = json!([
        SCHEMA,
        record["pid"],
        record["start"],
        record["boot_id"],
        record["terminal_id"],
        record["operation_id"],
        record["tag"],
        record["state"],
    ]);
    let action = Action::Terminal(TerminalAction::Identity);
    let mut replies = vec![
        result(46, "", ""),
        result(49, "", ""),
        result(0, "{private-malformed-record", ""),
        result(0, &positional.to_string(), ""),
        result(0, &format!("{}{record}", " ".repeat(1041)), ""),
    ];
    for (field, value) in [
        ("schema", "sandbox-terminal-identity-v2"),
        ("tag", "wrong-tag"),
        ("start", "0"),
        ("unknown-field", "private-unknown-record-field"),
    ] {
        let mut conflicting = record.clone();
        conflicting[field] = json!(value);
        replies.push(result(0, &conflicting.to_string(), ""));
    }
    for reply in replies {
        fixture.server.runtime_fault(action, Fault::Reply(reply));
        let error = fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        assert!(!format!("{error} {error:?}").contains("private-"));
    }

    let mut wrong = record;
    wrong["start"] = json!("0");
    fixture
        .server
        .runtime_fault(action, Fault::Reply(result(0, &wrong.to_string(), "")));
    assert!(matches!(
        fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await,
        Err(Error::Internal(_))
    ));
    assert!(!actions(&fixture.server).contains(&TerminalAction::Read));
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_identity_distinguishes_sandbox_absence_from_an_absent_record() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    let absent = ProviderRef::new("box0000009");
    assert!(matches!(
        fixture
            .backend
            .inspect_terminal(absent, terminal.provider_ref.clone())
            .await,
        Err(Error::NotFound {
            resource: ResourceKind::Sandbox
        })
    ));
    let action = Action::Terminal(TerminalAction::Identity);
    fixture
        .server
        .runtime_fault(action, Fault::Reply(Reply::json(404, json!({}))));
    let outcome = fixture
        .backend
        .inspect_terminal(sandbox(), terminal.provider_ref.clone())
        .await;
    assert!(
        matches!(
            outcome,
            Err(Error::NotFound {
                resource: ResourceKind::Sandbox
            })
        ),
        "{outcome:?}"
    );
    for reply in [
        result(44, "unexpected stdout", ""),
        result(44, "", "unexpected stderr"),
        result(47, "", ""),
    ] {
        fixture.server.runtime_fault(action, Fault::Reply(reply));
        assert!(matches!(
            fixture
                .backend
                .inspect_terminal(sandbox(), terminal.provider_ref.clone())
                .await,
            Err(Error::BackendUnavailable { .. })
        ));
    }
    fixture
        .server
        .runtime_fault(action, Fault::Reply(result(44, "", "")));
    assert!(matches!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref)
            .await,
        Err(Error::NotFound {
            resource: ResourceKind::Terminal
        })
    ));
}

#[tokio::test]
async fn terminal_identity_preserves_exec_billing_refusals() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    fixture.server.runtime_fault(
        Action::Terminal(TerminalAction::Identity),
        Fault::Reply(Reply::json(402, json!({"error": "instance_suspended"}))),
    );
    let outcome = fixture
        .backend
        .inspect_terminal(sandbox(), terminal.provider_ref)
        .await;
    assert!(
        matches!(&outcome, Err(Error::SandboxStartRefused {
        backend_id,
        refusal: SandboxStartRefusal::Billing { reason: BillingRefusalReason::BillingRequired },
    }) if backend_id == BACKEND_ID),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn terminal_identity_preserves_the_bootstrap_listener_refusal() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    let calls = fixture.server.runtime_calls().len();
    fixture
        .server
        .runtime_fault(Action::Bootstrap, Fault::Reply(result(62, "", "")));
    let error = fixture
        .backend
        .inspect_terminal(sandbox(), terminal.provider_ref)
        .await
        .unwrap_err();
    assert!(
        matches!(source(&error), Some(Agent37AdapterError::RuntimeListener)),
        "{error:?}"
    );
    assert_eq!(
        &fixture.server.runtime_calls()[calls..],
        [Action::Controller, Action::Bootstrap, Action::Abandon]
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_identity_retains_state_and_reports_other_boots_as_exited() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    for state in [
        TerminalState::Ready,
        TerminalState::Exited,
        TerminalState::Failed,
    ] {
        update(&fixture.server, request.terminal_id, |terminal| {
            terminal.state = state
        });
        let read = fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap();
        assert_eq!(read.provider_ref, terminal.provider_ref);
        assert_eq!(read.state, state);
    }

    fixture
        .server
        .terminals(|state| state.boot = "00000000-0000-0000-0000-000000000002".to_owned());
    update(&fixture.server, request.terminal_id, |terminal| {
        terminal.state = TerminalState::Ready;
        terminal.transcript = Some(b"last boot".to_vec());
    });
    let recovered = fixture
        .backend
        .recover_terminal_create(request)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.provider_ref, terminal.provider_ref);
    assert_eq!(recovered.state, TerminalState::Exited);
    assert_eq!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap(),
        recovered
    );
    let read = fixture
        .backend
        .read_terminal(output_request(&terminal))
        .await
        .unwrap();
    assert_eq!(read.state, TerminalState::Exited);
    assert_eq!(read.bytes, b"last boot");
}
