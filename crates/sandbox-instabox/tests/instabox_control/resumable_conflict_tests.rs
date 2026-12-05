//! Transition conflict retries and operation identity checks.

use sandbox_interface::{Error, ProviderRef, SandboxResumableLifecycle, SandboxState};

use super::support::{
    fixture::Fixture,
    resumable::{MACHINE_PATH, RESUME_PATH, SUSPEND_PATH, observation},
    state::{MACHINE_ID, operation, provider_error},
    wire::Reply,
};

#[tokio::test]
async fn transition_conflict_waits_for_terminal_then_sends_one_fresh_post() {
    for (path, from, expected_poll, expected) in [
        (
            SUSPEND_PATH,
            "running",
            "/v1/operations/op_fixture-suspend-1?wait=30",
            SandboxState::Paused,
        ),
        (
            RESUME_PATH,
            "suspended",
            "/v1/operations/op_fixture-resume-1?wait=30",
            SandboxState::Ready,
        ),
    ] {
        let fixture = Fixture::empty().await;
        fixture.put_machine(observation(from, "idle_auto_pause"));
        fixture.reply_once(
            "POST",
            path,
            provider_error(409, "operation_conflict", true, None, Some("op_active")),
        );
        fixture.script_operation(
            "op_active",
            [
                operation("op_active", MACHINE_ID, "create", "running"),
                operation("op_active", MACHINE_ID, "create", "succeeded"),
            ],
        );
        let backend = fixture.backend();
        let target = ProviderRef::new(MACHINE_ID);
        let result = if path == SUSPEND_PATH {
            backend.pause_sandbox(target).await
        } else {
            backend.resume_sandbox(target).await
        };
        assert!(
            matches!(result, Ok(ref machine) if machine.state == expected),
            "{result:?}"
        );
        let calls = fixture.captured();
        assert_eq!(
            calls
                .iter()
                .map(|call| call.path.as_str())
                .collect::<Vec<_>>(),
            [
                MACHINE_PATH,
                path,
                "/v1/operations/op_active?wait=30",
                "/v1/operations/op_active?wait=30",
                path,
                expected_poll,
                MACHINE_PATH,
            ]
        );
        assert_ne!(
            calls[1].headers["idempotency-key"],
            calls[4].headers["idempotency-key"]
        );
    }
}

#[tokio::test]
async fn a_second_transition_conflict_does_not_dispatch_again() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("suspended", "idle_auto_pause"));
    for id in ["op_first", "op_second"] {
        fixture.reply_once(
            "POST",
            RESUME_PATH,
            provider_error(409, "operation_conflict", true, None, Some(id)),
        );
        fixture.script_operation(id, [operation(id, MACHINE_ID, "create", "succeeded")]);
    }
    let result = fixture
        .backend()
        .resume_sandbox(ProviderRef::new(MACHINE_ID))
        .await;
    assert!(
        matches!(result, Err(Error::Internal(ref error))
        if matches!(error.source_ref().downcast_ref::<sandbox_instabox::InstaboxAdapterError>(), Some(sandbox_instabox::InstaboxAdapterError::InvalidRequest))),
        "{result:?}"
    );
    let calls = fixture.captured();
    assert_eq!(
        calls
            .iter()
            .map(|call| call.path.as_str())
            .collect::<Vec<_>>(),
        [
            MACHINE_PATH,
            RESUME_PATH,
            "/v1/operations/op_first?wait=30",
            RESUME_PATH,
        ]
    );
}

#[tokio::test]
async fn suspend_rejects_an_acknowledgment_for_another_action_or_machine() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("running", "idle_auto_pause"));
    let backend = fixture.backend();
    for (kind, machine) in [
        ("resume", MACHINE_ID),
        ("suspend", "m_aaaaaaaaaaaaaaaaaaaaaaaaab"),
    ] {
        fixture.reply_once(
            "POST",
            SUSPEND_PATH,
            Reply::json(202, operation("op_wrong", machine, kind, "succeeded")),
        );
        let result = backend.pause_sandbox(ProviderRef::new(MACHINE_ID)).await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{result:?}"
        );
    }
    assert_eq!(fixture.captured().len(), 4);
}
