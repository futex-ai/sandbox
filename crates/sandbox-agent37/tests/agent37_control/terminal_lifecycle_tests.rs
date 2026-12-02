//! Durable terminal creation, recovery, and restored cleanup over local TLS.

use std::time::Duration;

use sandbox_interface::{
    Error, OperationId, ResourceKind, SandboxLifetime, SandboxTerminals, TerminalState,
    exercise_terminals,
};
use serde_json::json;

use super::support::{
    Action, Fault, Reply, TerminalAction,
    terminal_fixture::{
        self as terminal, PREFIX, actions, expected_terminal, output_request, result, sandbox,
        update,
    },
};

#[tokio::test]
async fn terminal_probe_passes_in_both_lifetimes_and_abandons_every_attempt() {
    use TerminalAction::*;

    for lifetime in [
        SandboxLifetime::IdleAutoPause,
        SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        },
    ] {
        let fixture = terminal::start().await;
        exercise_terminals(&fixture.backend, &fixture.backend, "general", lifetime)
            .await
            .unwrap();
        assert_eq!(
            actions(&fixture.server),
            [
                Init, Identity, Supervise, Identity, Init, Identity, Identity, Identity,
                StageInput, Input, Identity, Read, Download, Close,
            ],
            "{lifetime:?}"
        );
        assert_eq!(fixture.server.pending_attempts(), 0);
        assert_eq!(fixture.server.remaining_instances(), 0);
    }
}

#[tokio::test]
async fn terminal_init_requires_a_clean_empty_ack_before_identity_or_launch() {
    let fixture = terminal::start().await;
    assert_eq!(fixture.running().await, sandbox());
    for reply in [
        result(46, "", ""),
        result(0, "private-init-stdout", ""),
        result(0, "", "private-init-stderr"),
    ] {
        fixture
            .server
            .runtime_fault(Action::Terminal(TerminalAction::Init), Fault::Reply(reply));
        let error = fixture
            .backend
            .create_terminal(terminal::create_request())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        assert!(!format!("{error} {error:?}").contains("private-init"));
        assert_eq!(fixture.server.pending_attempts(), 0);
    }
    let terminal_calls: Vec<_> = fixture
        .server
        .runtime_calls()
        .into_iter()
        .filter(|call| matches!(call, Action::Terminal(_)))
        .collect();
    assert_eq!(terminal_calls, [Action::Terminal(TerminalAction::Init); 3]);
}

#[tokio::test]
async fn terminal_create_polls_one_identity_attempt_and_reuses_the_record() {
    use TerminalAction::*;

    let fixture = terminal::start().await;
    assert_eq!(fixture.running().await, sandbox());
    fixture
        .server
        .terminals(|state| state.identities_before_publish = 1);
    let mut request = terminal::create_request();
    request.cwd = Some("/workspace/private-terminal-cwd".to_owned());
    assert!(!format!("{request:?} {request:#?}").contains("private-terminal-cwd"));
    let before = fixture.server.requests().len();

    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    assert_eq!(terminal, expected_terminal(request.terminal_id));
    assert_eq!(
        actions(&fixture.server),
        [Init, Identity, Supervise, Identity, Identity]
    );
    let manifests = fixture.server.manifests();
    let operations: Vec<_> = manifests
        .iter()
        .map(|value| value["operation"].as_str().unwrap())
        .collect();
    assert_eq!(
        operations,
        ["terminal_init", "terminal_identity", "terminal_supervise"]
    );
    assert_eq!(manifests[2]["cwd"], "/workspace/private-terminal-cwd");
    assert_eq!(manifests[2]["tag_prefix"], PREFIX);
    assert_eq!(manifests[2]["log_limit"], request.provider_log_limit);
    let calls = fixture.server.requests();
    assert_eq!(
        calls[before..]
            .iter()
            .filter(|call| call.method == "GET")
            .count(),
        1
    );
    let launch = calls
        .iter()
        .find(|call| call.body["background"] == true)
        .unwrap();
    let command = launch.body["command"].as_str().unwrap();
    assert!(command.starts_with("/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c "));
    assert!(command.ends_with(&format!(
        " terminal-supervise {PREFIX}{}",
        request.terminal_id
    )));
    assert!(!command.contains("private-terminal-cwd"));

    assert_eq!(
        fixture.backend.create_terminal(request).await.unwrap(),
        terminal
    );
    assert_eq!(
        actions(&fixture.server),
        [
            Init, Identity, Supervise, Identity, Identity, Init, Identity
        ]
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_recovery_adopts_only_the_original_operation_after_an_uncertain_launch() {
    let fixture = terminal::start().await;
    assert_eq!(fixture.running().await, sandbox());
    let mut request = terminal::create_request();
    request.cwd = Some("/workspace/private-terminal-cwd".to_owned());
    assert_eq!(
        fixture
            .backend
            .recover_terminal_create(request.clone())
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        actions(&fixture.server),
        [TerminalAction::Init, TerminalAction::Identity]
    );

    fixture.server.runtime_fault(
        Action::Terminal(TerminalAction::Supervise),
        Fault::DispatchedReply(Reply::json(
            200,
            json!({"unexpected": "private-start-reply"}),
        )),
    );
    let error = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    for private in [
        "private-start-reply",
        "private-terminal-cwd",
        "/home/node/.sandbox-runtime",
    ] {
        assert!(!format!("{error} {error:?}").contains(private));
    }
    update(&fixture.server, request.terminal_id, |terminal| {
        terminal.state = TerminalState::Exited
    });
    let recovered = fixture
        .backend
        .recover_terminal_create(request.clone())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        recovered.provider_ref,
        expected_terminal(request.terminal_id).provider_ref
    );
    assert_eq!(recovered.state, TerminalState::Exited);
    request.operation_id = OperationId::new();
    assert!(matches!(
        fixture.backend.recover_terminal_create(request).await,
        Err(Error::Internal(_))
    ));
    assert_eq!(
        actions(&fixture.server)
            .iter()
            .filter(|&&action| action == TerminalAction::Supervise)
            .count(),
        1
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_launch_keeps_its_bundle_when_exec_reports_invalid_wake() {
    let fixture = terminal::start().await;
    assert_eq!(fixture.running().await, sandbox());
    fixture.server.runtime_fault(
        Action::Terminal(TerminalAction::Supervise),
        Fault::Reply(Reply::json(400, json!({"error": "invalid_request"}))),
    );
    let error = fixture
        .backend
        .create_terminal(terminal::create_request())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    assert_eq!(fixture.server.pending_attempts(), 1);
}

#[tokio::test]
async fn terminal_restore_cleanup_requires_an_empty_success_and_removes_records() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    for reply in [
        result(49, "", ""),
        result(0, "private-cleanup", ""),
        result(0, "", "private-cleanup"),
    ] {
        fixture.server.runtime_fault(
            Action::Terminal(TerminalAction::RestoreCleanup),
            Fault::Reply(reply),
        );
        let error = fixture
            .backend
            .clean_restored_terminals(sandbox())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        assert!(!format!("{error:?} {error}").contains("private-cleanup"));
    }
    fixture
        .backend
        .clean_restored_terminals(sandbox())
        .await
        .unwrap();
    assert!(matches!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await,
        Err(Error::NotFound {
            resource: ResourceKind::Terminal
        }),
    ));
    assert!(matches!(
        fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await,
        Err(Error::NotFound {
            resource: ResourceKind::Terminal
        }),
    ));
    assert_eq!(
        fixture
            .backend
            .recover_terminal_create(request)
            .await
            .unwrap(),
        None
    );
    let manifests: Vec<_> = fixture
        .server
        .manifests()
        .into_iter()
        .filter(|manifest| manifest["operation"] == "terminal_restore_cleanup")
        .collect();
    assert_eq!(
        manifests,
        vec![
            json!({"operation": "terminal_restore_cleanup",
        "drive_mount": "/drives/me", "drive_directory": "/tmp/sandbox-drive",
        "tag_prefix": PREFIX});
            4
        ]
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}
