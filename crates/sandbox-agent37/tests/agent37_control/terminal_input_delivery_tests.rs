//! Exact input acknowledgments and the transport dispatch boundary.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{
    BillingRefusalReason, Error, ResourceKind, SandboxStartRefusal, SandboxTerminals,
};
use serde_json::json;
use tokio::{sync::Notify, time::advance};

use super::support::{
    Action, Fault, Reply, TerminalAction, instance_for, manual_time,
    terminal_fixture::{self as terminal, input_request, result, sandbox},
};

const INPUT: &[u8] = b"private-terminal-input\0\xff";

#[tokio::test]
async fn terminal_input_maps_proven_refusals_and_ambiguous_acknowledgments() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    let action = Action::Terminal(TerminalAction::Input);
    let request = input_request(&terminal, INPUT);
    assert!(!format!("{request:?} {request:#?}").contains("private-terminal-input"));
    for (code, expected) in [
        (44, "missing"),
        (46, "refused"),
        (49, "refused"),
        (51, "unavailable"),
        (53, "unavailable"),
        (85, "unavailable"),
    ] {
        fixture
            .server
            .runtime_fault(action, Fault::Reply(result(code, "", "")));
        let error = fixture
            .backend
            .write_terminal(request.clone())
            .await
            .unwrap_err();
        assert_eq!(input_error(&error), expected, "exit {code}");
        assert_eq!(fixture.server.pending_attempts(), 0);
    }
    fixture
        .server
        .terminals(|state| assert!(state.inputs.is_empty()));

    for reply in [
        result(0, "{\"extra\":\"private-ack\"}\n", ""),
        result(0, "{}", ""),
        result(0, "{", ""),
        result(0, "{}\n", "private-ack"),
        result(50, "", ""),
        result(86, "", ""),
        result(51, "private-ack", ""),
        Reply::json(
            200,
            json!({"exit_code": 0, "stdout": "{}\n", "stderr": "", "truncated": true}),
        ),
        Reply::json(
            503,
            json!({"error": "unrecognized", "message": "private-ack"}),
        ),
    ] {
        fixture
            .server
            .runtime_fault(action, Fault::DispatchedReply(reply));
        let error = fixture
            .backend
            .write_terminal(request.clone())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::DeliveryUnknown));
        for private in [
            "private-terminal-input",
            "private-ack",
            &terminal.provider_log_path,
        ] {
            assert!(!format!("{error} {error:?}").contains(private));
        }
        assert_eq!(fixture.server.pending_attempts(), 0);
    }
    fixture
        .server
        .terminals(|state| assert_eq!(state.inputs, [INPUT; 9]));
}

fn input_error(error: &Error) -> &str {
    match error {
        Error::NotFound {
            resource: ResourceKind::Terminal,
        } => "missing",
        Error::Internal(_) => "refused",
        Error::BackendUnavailable { .. } => "unavailable",
        _ => "unexpected",
    }
}

#[tokio::test]
async fn terminal_input_preserves_billing_only_before_possible_delivery() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    let action = Action::Terminal(TerminalAction::Input);
    let refusal = Reply::json(402, json!({"error": "instance_suspended"}));
    let request = input_request(&terminal, INPUT);
    fixture
        .server
        .runtime_fault(action, Fault::Reply(refusal.clone()));
    let first = fixture.backend.write_terminal(request.clone()).await;
    assert!(
        matches!(
            first,
            Err(Error::SandboxStartRefused {
                refusal: SandboxStartRefusal::Billing {
                    reason: BillingRefusalReason::BillingRequired
                },
                ..
            })
        ),
        "{first:?}"
    );

    let gate = Arc::new(Notify::new());
    let stalled = Reply::disconnect().after(Some(gate.clone()));
    fixture.server.runtime_fault(action, Fault::Reply(stalled));
    fixture.server.runtime_fault(action, Fault::Reply(refusal));
    let disconnect = async {
        fixture.server.wait_action(action, 2).await;
        gate.notify_one();
    };
    let (ambiguous, ()) = tokio::join!(fixture.backend.write_terminal(request), disconnect);
    assert!(
        matches!(ambiguous, Err(Error::DeliveryUnknown)),
        "{ambiguous:?}"
    );
    assert_eq!(
        fixture
            .server
            .runtime_calls()
            .iter()
            .filter(|&&call| call == action)
            .count(),
        3
    );
}

#[tokio::test]
async fn terminal_input_cutoff_after_never_started_replies_is_unavailable() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    manual_time(async {
        let action = Action::Terminal(TerminalAction::Input);
        let disconnected = Arc::new(Notify::new());
        let reply = Reply::json(503, json!({"error": "try_again"}))
            .report_disconnect(Some(disconnected.clone()));
        fixture.server.runtime_fault(action, Fault::Repeat(reply));
        let clock = async {
            disconnected.notified().await;
            advance(Duration::from_millis(101)).await;
            disconnected.notified().await;
            advance(Duration::from_secs(28)).await;
        };
        let request = input_request(&terminal, INPUT);
        let (result, ()) = tokio::join!(fixture.backend.write_terminal(request), clock);
        assert!(
            matches!(result, Err(Error::BackendUnavailable { .. })),
            "{result:?}"
        );
        fixture
            .server
            .terminals(|state| assert_eq!(state.inputs.len(), 0));
    })
    .await;
}

#[tokio::test]
async fn terminal_input_deadline_after_dispatch_is_unknown_and_delivers_once() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    manual_time(async {
        let action = Action::Terminal(TerminalAction::Input);
        fixture
            .server
            .runtime_fault(action, Fault::DispatchedReply(Reply::stall(200)));
        let clock = async {
            fixture.server.wait_action(action, 1).await;
            advance(Duration::from_millis(28_001)).await;
        };
        let (result, ()) = tokio::join!(
            fixture
                .backend
                .write_terminal(input_request(&terminal, INPUT)),
            clock
        );
        assert!(matches!(result, Err(Error::DeliveryUnknown)));
        fixture
            .server
            .terminals(|state| assert_eq!(state.inputs, [INPUT]));
        assert_eq!(fixture.server.pending_attempts(), 0);
    })
    .await;
}

#[tokio::test]
async fn terminal_input_refuses_dispatch_without_time_for_its_reply() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    manual_time(async {
        let gate = Arc::new(Notify::new());
        let requests = fixture.server.requests();
        let row = instance_for(sandbox().as_str(), &requests[0].body);
        fixture
            .server
            .reply(Reply::json(200, row).after(Some(gate.clone())));
        let clock = async {
            fixture.server.wait_requests(requests.len() + 1).await;
            advance(Duration::from_millis(27_001)).await;
            gate.notify_one();
        };
        let request = input_request(&terminal, INPUT);
        let (result, ()) = tokio::join!(fixture.backend.write_terminal(request), clock);
        assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
        assert!(
            !fixture
                .server
                .runtime_calls()
                .contains(&Action::Terminal(TerminalAction::Input))
        );
        fixture
            .server
            .terminals(|state| assert_eq!(state.input_chunks, [(0, INPUT.len())]));
        assert_eq!(fixture.server.pending_attempts(), 0);
    })
    .await;
}

#[tokio::test]
async fn terminal_input_recovers_a_lost_reply_by_name_without_delivering_twice() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    let action = Action::Terminal(TerminalAction::Input);
    let key = Action::Terminal(TerminalAction::InputKey);
    fixture.server.runtime_fault(key, Fault::LostResult);
    fixture.server.runtime_fault(action, Fault::LostResult);
    fixture
        .backend
        .write_terminal(input_request(&terminal, INPUT))
        .await
        .unwrap();
    assert_eq!(
        fixture
            .server
            .runtime_calls()
            .iter()
            .filter(|&&call| call == action)
            .count(),
        2
    );
    assert_eq!(
        fixture
            .server
            .runtime_calls()
            .iter()
            .filter(|&&call| call == key)
            .count(),
        2
    );
    assert_eq!(
        fixture
            .server
            .runtime_actions()
            .iter()
            .filter(|&&call| call == key)
            .count(),
        1
    );
    fixture
        .server
        .terminals(|state| assert_eq!(state.inputs, [INPUT]));
    assert_eq!(fixture.server.pending_attempts(), 0);
}
