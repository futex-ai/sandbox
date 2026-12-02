//! Shared image conformance flow over the fake Agent37 control and exec planes.

use sandbox_interface::{
    BackendTerminal, BackendTerminalOutput, PortIngress, ProviderRef, SandboxPortIngressMock,
    SandboxTerminalsMock, TerminalState,
    conformance::{BackendConformance, exercise_backend},
};
use unimock::{MockFn, Unimock, matching};

use super::{
    image_tests::{maintenance_steps, phase_scripts},
    support::{Fixture, runtime_image::STEPS},
};

#[tokio::test]
async fn image_shared_probe_prepares_captures_retains_and_cleans_sources() {
    let fixture = Fixture::start().await;
    let backend = &fixture.backend;
    let pending_capabilities = Unimock::new((
        SandboxPortIngressMock::port_ingress
            .some_call(matching!(_))
            .returns(Ok(PortIngress::new("https://unused.example", None))),
        SandboxTerminalsMock::clean_restored_terminals
            .each_call(matching!(_))
            .answers(&|_, _| Ok(())),
        SandboxTerminalsMock::create_terminal
            .some_call(matching!(_))
            .returns(Ok(terminal())),
        SandboxTerminalsMock::recover_terminal_create
            .some_call(matching!(_))
            .returns(Ok(Some(terminal()))),
        SandboxTerminalsMock::inspect_terminal
            .some_call(matching!(_, _))
            .returns(Ok(terminal())),
        SandboxTerminalsMock::write_terminal
            .some_call(matching!(_))
            .returns(Ok(())),
        SandboxTerminalsMock::read_terminal
            .some_call(matching!(_))
            .returns(Ok(BackendTerminalOutput {
                bytes: b"conformance\n".to_vec(),
                next_offset: 12,
                total_size: 12,
                state: TerminalState::Ready,
                exit_code: None,
                overflowed: false,
            })),
        SandboxTerminalsMock::close_terminal
            .each_call(matching!(_, _))
            .answers(&|_, _, _| Ok(())),
    ));
    let result = exercise_backend(
        BackendConformance {
            lifecycle: backend,
            resumable: backend,
            snapshots: backend,
            images: backend,
            processes: backend,
            files: backend,
            terminals: &pending_capabilities,
            ingress: &pending_capabilities,
        },
        "general",
    )
    .await;
    assert_eq!(fixture.server.remaining_instances(), 0);
    assert_eq!(fixture.server.remaining_templates(), 0);
    assert!(matches!(result, Ok(())), "{result:?}");
    assert_eq!(
        phase_scripts(&fixture),
        [
            "set -eu\ntest -f /tmp/sandbox-conformance-input.bin",
            "set -eu\ntrue",
            "set -eu\nexit 7",
        ]
    );
    assert_eq!(maintenance_steps(&fixture), STEPS);
}

fn terminal() -> BackendTerminal {
    BackendTerminal {
        provider_ref: ProviderRef::new("fixture-terminal"),
        provider_log_path: "/tmp/fixture-terminal-log".to_owned(),
        state: TerminalState::Ready,
    }
}
