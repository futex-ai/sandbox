//! Shared terminal conformance over the Agent37 exec routes.

use std::time::Duration;

use sandbox_interface::{SandboxLifetime, exercise_terminals};

use super::support::{Action, TerminalAction, terminal_fixture as terminal};

#[tokio::test]
async fn terminal_probe_passes_in_both_lifetimes_and_abandons_every_attempt() {
    use TerminalAction::*;
    let terminal_action = Action::Terminal;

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
            fixture
                .server
                .runtime_actions()
                .into_iter()
                .filter(|action| matches!(action, Action::Terminal(_) | Action::Download))
                .collect::<Vec<_>>(),
            [
                terminal_action(Init),
                terminal_action(Identity),
                terminal_action(CheckTools),
                terminal_action(Supervise),
                terminal_action(Identity),
                terminal_action(Init),
                terminal_action(Identity),
                terminal_action(Identity),
                terminal_action(Identity),
                terminal_action(InputKey),
                terminal_action(StageInput),
                terminal_action(Input),
                terminal_action(Identity),
                terminal_action(Read),
                Action::Download,
                terminal_action(Close),
            ],
            "{lifetime:?}"
        );
        assert_eq!(fixture.server.pending_attempts(), 0);
        assert_eq!(fixture.server.remaining_instances(), 0);
    }
}
