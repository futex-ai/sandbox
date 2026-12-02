//! Terminal template prerequisite refusals over the Agent37 exec routes.

use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{Error, SandboxTerminals};

use super::support::{
    Action, CREATED, Fault, Fixture, TerminalAction, config,
    terminal_fixture::{self as terminal, PREFIX, python_commands, result, sandbox},
};

#[tokio::test]
async fn terminal_create_refuses_missing_prerequisites_before_launch() {
    let conventions = Agent37RuntimeConventions::default()
        .with_terminal_tag_prefix(PREFIX)
        .unwrap()
        .with_accounts("node", "fixture-workload")
        .unwrap();
    let fixture =
        Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await;
    assert_eq!(fixture.running().await, sandbox());
    for reply in [
        result(90, "", ""),
        result(90, "private-output", "private-diagnostic"),
    ] {
        fixture.server.runtime_fault(
            Action::Terminal(TerminalAction::CheckTools),
            Fault::Reply(reply),
        );
        let outcome = fixture
            .backend
            .create_terminal(terminal::create_request())
            .await;
        assert!(
            matches!(&outcome, Err(Error::Internal(error))
            if error.source_ref().to_string()
                == "Agent37 terminal template prerequisite /bin/bash is missing or invalid"),
            "{outcome:?}"
        );
        assert!(!format!("{outcome:?}").contains("private-"));
    }
    assert!(
        !fixture
            .server
            .runtime_calls()
            .contains(&Action::Terminal(TerminalAction::Supervise))
    );
    let commands = fixture.server.requests();
    let probes: Vec<_> = commands
        .iter()
        .filter_map(|request| request.body["command"].as_str())
        .flat_map(python_commands)
        .filter_map(|(source, args)| source.contains("def check_terminal_tools(").then_some(args))
        .collect();
    assert_eq!(probes, [["fixture-workload", "/bin/bash"]; 2]);
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_restore_cleanup_refuses_missing_prerequisites_before_removal() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    for (code, expected) in [
        (
            91,
            "Agent37 terminal template prerequisite /usr/bin/pkill is missing or invalid",
        ),
        (
            92,
            "Agent37 terminal template prerequisite /usr/bin/pgrep is missing or invalid",
        ),
    ] {
        fixture.server.runtime_fault(
            Action::Terminal(TerminalAction::CheckTools),
            Fault::Reply(result(code, "", "")),
        );
        let outcome = fixture.backend.clean_restored_terminals(sandbox()).await;
        assert!(
            matches!(&outcome, Err(Error::Internal(error))
            if error.source_ref().to_string() == expected),
            "{outcome:?}"
        );
    }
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
