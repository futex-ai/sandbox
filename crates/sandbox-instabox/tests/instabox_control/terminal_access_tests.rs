//! Terminal access during manual suspension and resume with a fresh boot.

use sandbox_interface::{
    Error, SandboxResumableLifecycle, SandboxState, SandboxTerminals, TerminalState,
};

use super::{
    runtime_access_tests::{logged, logs},
    support::{
        resumable::{call_targets, machine_reads, observation},
        state::MACHINE_ID,
        terminal_fixture::{
            TerminalFixture, create_request, input_request, output_request, sandbox,
        },
        terminal_routes::log_key,
    },
};

#[tokio::test]
async fn terminal_create_returns_internal_when_workload_boundary_refuses() {
    let fixture = TerminalFixture::start().await;
    fixture.api.runtime(|runtime| runtime.boundary_exit = 60);

    let result = fixture.backend.create_terminal(create_request()).await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.actions, ["bootstrap", "abandon"]);
        assert_eq!(runtime.terminals.launches, 0);
        assert_eq!(runtime.active_attempts(), 0);
    });
}

#[tokio::test]
async fn terminal_gate_refuses_all_calls_on_manual_suspend_and_resume_honors_record_boot() {
    let fixture = TerminalFixture::start().await;
    fixture
        .api
        .put_machine(observation("running", "idle_auto_pause"));
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    fixture.api.runtime(|runtime| {
        runtime.files.contents.insert(
            log_key(MACHINE_ID, &request.terminal_id.to_string()),
            b"retained transcript".to_vec(),
        );
    });
    fixture.backend.pause_sandbox(sandbox()).await.unwrap();
    logs(
        &fixture.api,
        MACHINE_ID,
        &[logged(MACHINE_ID, "suspend", "succeeded", Some("request"))],
    );
    let before = fixture.api.captured().len();
    let backend = &fixture.backend;
    let results = [
        backend.create_terminal(request.clone()).await.map(|_| ()),
        backend.recover_terminal_create(request).await.map(|_| ()),
        backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .map(|_| ()),
        backend
            .read_terminal(output_request(&terminal))
            .await
            .map(|_| ()),
        backend
            .write_terminal(input_request(&terminal, b"unreachable"))
            .await,
        backend
            .close_terminal(sandbox(), terminal.provider_ref.clone())
            .await,
        backend.clean_restored_terminals(sandbox()).await,
    ];
    for result in results {
        assert!(matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Paused
            })
        ));
    }
    assert_eq!(
        call_targets(&fixture.api.captured()[before..]),
        machine_reads(true).repeat(7)
    );

    backend.resume_sandbox(sandbox()).await.unwrap();
    assert_eq!(
        backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap()
            .state,
        TerminalState::Ready
    );
    fixture
        .api
        .put_machine(observation("suspended", "idle_auto_pause"));
    logs(
        &fixture.api,
        MACHINE_ID,
        &[logged(MACHINE_ID, "suspend", "succeeded", Some("idle"))],
    );
    let before = fixture.api.captured().len();
    let wakes_on_use = backend
        .inspect_terminal(sandbox(), terminal.provider_ref.clone())
        .await;
    assert!(matches!(wakes_on_use, Ok(ref terminal) if terminal.state == TerminalState::Ready));
    assert!(
        fixture.api.captured()[before..]
            .iter()
            .all(|request| { request.method == "GET" || request.path.ends_with("/exec") })
    );
    backend.pause_sandbox(sandbox()).await.unwrap();
    fixture.api.set_resume_processes_preserved(false);
    fixture
        .api
        .runtime(|runtime| runtime.terminals.boot = Some("00000000-0000-0000-0000-000000000002"));
    backend.resume_sandbox(sandbox()).await.unwrap();
    let resumed = backend
        .inspect_terminal(sandbox(), terminal.provider_ref.clone())
        .await
        .unwrap();
    assert_eq!(resumed.provider_ref, terminal.provider_ref);
    assert_eq!(resumed.state, TerminalState::Exited);
    let output = backend
        .read_terminal(output_request(&terminal))
        .await
        .unwrap();
    assert_eq!(output.state, TerminalState::Exited);
    assert_eq!(output.bytes, b"retained transcript");
}
