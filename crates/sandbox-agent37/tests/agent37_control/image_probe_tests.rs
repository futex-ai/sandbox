//! Complete backend conformance over the fake Agent37 control and exec planes.

use sandbox_interface::{
    TerminalState,
    conformance::{BackendConformance, exercise_backend},
};

use super::{
    image_tests::{maintenance_steps, phase_scripts},
    support::{Fixture, runtime_image::STEPS},
};

#[tokio::test]
async fn agent37_adapter_satisfies_the_shared_conformance_harness() {
    let fixture = Fixture::start().await;
    let backend = &fixture.backend;
    let result = exercise_backend(
        BackendConformance {
            lifecycle: backend,
            resumable: backend,
            snapshots: backend,
            images: backend,
            processes: backend,
            files: backend,
            terminals: backend,
            ingress: backend,
        },
        "general",
    )
    .await;
    assert_eq!(fixture.server.remaining_instances(), 0);
    assert_eq!(fixture.server.remaining_templates(), 0);
    result.expect("Agent37 adapter should conform");
    assert_eq!(fixture.server.pending_attempts(), 0);
    assert_eq!(
        fixture.server.terminals(|terminals| {
            terminals
                .records
                .values()
                .map(|terminal| terminal.state)
                .collect::<Vec<_>>()
        }),
        [TerminalState::Exited]
    );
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
