//! Shared image conformance with production InstaBox clients and terminal and ingress stubs.

use std::sync::{Arc, Mutex};

use sandbox_interface::{
    BackendTerminal, BackendTerminalOutput, PortIngress, ProviderRef, SandboxPortIngressMock,
    SandboxTerminalsMock, TerminalState,
    conformance::{BackendConformance, exercise_backend},
};
use unimock::{MockFn, Unimock, matching};

use super::support::{
    fixture::Fixture, image_phases::PhaseReply, image_routes::ENTRIES, state::MACHINE_ID,
};

#[tokio::test]
async fn shared_image_probe_passes_in_the_backend_harness_with_stub_terminals_and_ingress() {
    let fixture = Fixture::start().await;
    let original = fixture.machine(MACHINE_ID);
    fixture.runtime(|runtime| {
        runtime.image.phases.extend([
            PhaseReply::capture(0, 0),
            PhaseReply::capture(0, 0),
            PhaseReply::capture(0, 7),
        ])
    });

    let terminal_ref = ProviderRef::new("fixture-terminal");
    let closed = Arc::new(Mutex::new(None));
    let stubs = stubs(terminal_ref.clone(), closed.clone());
    let backend = fixture.backend();
    let result = exercise_backend(
        BackendConformance {
            lifecycle: &backend,
            resumable: &backend,
            snapshots: &backend,
            images: &backend,
            processes: &backend,
            files: &backend,
            terminals: &stubs,
            ingress: &stubs,
        },
        "general",
    )
    .await;
    assert!(matches!(result, Ok(())), "{result:?}");

    assert_eq!(fixture.machine_count(), 1);
    assert_eq!(fixture.machine(MACHINE_ID), original);
    assert_eq!(fixture.snapshot_count(), 0);
    assert_eq!(*closed.lock().unwrap(), Some(terminal_ref));
    let requests = fixture.captured();
    let captured_sources: Vec<_> = requests
        .iter()
        .filter(|request| request.method == "POST")
        .filter_map(|request| {
            request
                .path
                .strip_prefix("/v1/machines/")?
                .strip_suffix("/snapshots")
        })
        .collect();
    let [ordinary_source, image_source] = captured_sources.as_slice() else {
        panic!("expected one ordinary snapshot and one prepared image snapshot");
    };
    assert_ne!(ordinary_source, image_source);
    fixture.runtime(|runtime| {
        assert_eq!(runtime.active_attempts(), 0);
        assert!(runtime.image.phases.is_empty());
        let steps: Vec<_> = runtime
            .image
            .calls
            .iter()
            .map(|call| call.entry.as_str())
            .collect();
        assert_eq!(steps, ENTRIES);
        assert!(
            runtime
                .image
                .calls
                .iter()
                .all(|call| call.machine == *image_source)
        );
        assert_eq!(
            runtime.files.contents[&(
                (*image_source).to_owned(),
                "/tmp".to_owned(),
                "sandbox-conformance-input.bin".to_owned(),
            )],
            b"input"
        );
    });
}

fn stubs(terminal_ref: ProviderRef, closed: Arc<Mutex<Option<ProviderRef>>>) -> Unimock {
    let terminal = BackendTerminal {
        provider_ref: terminal_ref,
        provider_log_path: "/fixture/terminal.log".to_owned(),
        state: TerminalState::Ready,
    };
    Unimock::new((
        SandboxTerminalsMock::clean_restored_terminals
            .next_call(matching!(_))
            .returns(Ok(())),
        SandboxTerminalsMock::clean_restored_terminals
            .next_call(matching!(_))
            .returns(Ok(())),
        SandboxTerminalsMock::create_terminal
            .next_call(matching!(_))
            .returns(Ok(terminal.clone())),
        SandboxTerminalsMock::recover_terminal_create
            .next_call(matching!(_))
            .returns(Ok(Some(terminal.clone()))),
        SandboxTerminalsMock::inspect_terminal
            .next_call(matching!(_, _))
            .returns(Ok(terminal)),
        SandboxTerminalsMock::write_terminal
            .next_call(matching!(_))
            .returns(Ok(())),
        SandboxTerminalsMock::read_terminal
            .next_call(matching!(_))
            .returns(Ok(BackendTerminalOutput {
                bytes: Vec::new(),
                next_offset: 0,
                total_size: 0,
                state: TerminalState::Ready,
                exit_code: None,
                overflowed: false,
            })),
        SandboxTerminalsMock::close_terminal
            .next_call(matching!(_, _))
            .answers_arc(Arc::new(move |_, _, provider| {
                *closed.lock().unwrap() = Some(provider);
                Ok(())
            })),
        SandboxPortIngressMock::port_ingress
            .some_call(matching!(_))
            .returns(Ok(PortIngress::new("https://fixture.invalid", None))),
    ))
}
