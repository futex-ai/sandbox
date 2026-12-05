//! Read-only admission uses the inspection state without waking a sandbox.

use std::time::Duration;

use sandbox_interface::{
    BackendReadOnlyExecRequest, Error, ProviderRef, SandboxProcesses, SandboxState,
};

use super::{
    runtime_access_tests::{LOGS_PATH, logged, logs, one_shot},
    support::{
        fixture::Fixture,
        resumable::{MACHINE_PATH, observation},
        state::MACHINE_ID,
    },
};

#[tokio::test]
async fn read_only_exec_refuses_wake_on_use_suspends_with_the_inspection_state() {
    for (machine, trigger, expected_reads) in [
        (
            observation("suspended", "idle_auto_pause"),
            "idle",
            &[MACHINE_PATH][..],
        ),
        (
            one_shot("suspended"),
            "memory_pressure",
            &[MACHINE_PATH, LOGS_PATH][..],
        ),
    ] {
        let fixture = Fixture::start().await;
        fixture.put_machine(machine);
        logs(
            &fixture,
            MACHINE_ID,
            &[logged(MACHINE_ID, "suspend", "succeeded", Some(trigger))],
        );
        let result = fixture
            .backend()
            .read_only_exec(BackendReadOnlyExecRequest {
                sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
                cwd: "/workspace".to_owned(),
                executable: "/bin/true".to_owned(),
                args: Vec::new(),
                output_limit: 4096,
                timeout: Duration::from_secs(30),
            })
            .await;
        assert!(
            matches!(
                result,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Paused
                })
            ),
            "{trigger}: {result:?}"
        );
        let captured = fixture.captured();
        assert!(captured.iter().all(|row| row.method == "GET"));
        assert_eq!(
            captured
                .iter()
                .map(|row| row.path.as_str())
                .collect::<Vec<_>>(),
            expected_reads
        );
    }
}
