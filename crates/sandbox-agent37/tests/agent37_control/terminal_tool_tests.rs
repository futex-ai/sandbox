//! Terminal template prerequisite refusals over the Agent37 exec routes.

use sandbox_interface::{Error, SandboxTerminals};

use super::support::{
    Action, Fault, TerminalAction,
    terminal_fixture::{self as terminal, result, sandbox},
};

const MISSING_PREREQUISITE: &str = "Agent37 terminal template prerequisite is missing or invalid";

#[tokio::test]
async fn terminal_create_refuses_missing_prerequisites_before_launch() {
    let fixture = terminal::start().await;
    assert_eq!(fixture.running().await, sandbox());
    fixture.server.runtime_fault(
        Action::Terminal(TerminalAction::CheckTools),
        Fault::Reply(result(1, "", "")),
    );
    let outcome = fixture
        .backend
        .create_terminal(terminal::create_request())
        .await;
    assert!(
        matches!(&outcome, Err(Error::Internal(error))
        if error.source_ref().to_string() == MISSING_PREREQUISITE),
        "{outcome:?}"
    );
    assert!(
        !fixture
            .server
            .runtime_calls()
            .contains(&Action::Terminal(TerminalAction::Supervise))
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_restore_cleanup_refuses_missing_prerequisites_before_removal() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    fixture.server.runtime_fault(
        Action::Terminal(TerminalAction::CheckTools),
        Fault::Reply(result(1, "", "")),
    );
    let outcome = fixture.backend.clean_restored_terminals(sandbox()).await;
    assert!(
        matches!(&outcome, Err(Error::Internal(error))
        if error.source_ref().to_string() == MISSING_PREREQUISITE),
        "{outcome:?}"
    );
    assert!(
        !fixture
            .server
            .runtime_calls()
            .contains(&Action::Terminal(TerminalAction::RestoreCleanup))
    );
    assert_eq!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap(),
        terminal
    );
    assert_eq!(fixture.server.pending_attempts(), 0);
}
