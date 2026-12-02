//! Collected terminal action failures on the real exec wire.

use sandbox_interface::{Error, SandboxTerminals};

use super::support::{
    Action, Fault, TerminalAction,
    terminal_fixture::{self as terminal, output_request, result, sandbox},
};

#[tokio::test]
async fn terminal_collected_actions_report_busy_and_expired_as_unavailable() {
    let fixture = terminal::start().await;
    let (request, terminal) = terminal::create(&fixture).await;
    for code in [85, 86] {
        let fault = |action| {
            fixture
                .server
                .runtime_fault(Action::Terminal(action), Fault::Reply(result(code, "", "")));
        };
        fault(TerminalAction::Init);
        let init = fixture.backend.create_terminal(request.clone()).await;
        assert!(
            matches!(init, Err(Error::BackendUnavailable { .. })),
            "init {code}: {init:?}"
        );

        fault(TerminalAction::Identity);
        let identity = fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await;
        assert!(
            matches!(identity, Err(Error::BackendUnavailable { .. })),
            "identity {code}: {identity:?}"
        );

        fault(TerminalAction::Close);
        let close = fixture
            .backend
            .close_terminal(sandbox(), terminal.provider_ref.clone())
            .await;
        assert!(
            matches!(close, Err(Error::BackendUnavailable { .. })),
            "close {code}: {close:?}"
        );

        fault(TerminalAction::Read);
        let read = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await;
        assert!(
            matches!(read, Err(Error::BackendUnavailable { .. })),
            "read {code}: {read:?}"
        );

        fault(TerminalAction::RestoreCleanup);
        let cleanup = fixture.backend.clean_restored_terminals(sandbox()).await;
        assert!(
            matches!(cleanup, Err(Error::BackendUnavailable { .. })),
            "cleanup {code}: {cleanup:?}"
        );
    }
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
