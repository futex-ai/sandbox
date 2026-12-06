//! Resumable lifecycle state decisions and exact transition requests.

use sandbox_interface::{
    Error, ProviderRef, SandboxLifecycle, SandboxResumableLifecycle, SandboxState,
};
use serde_json::json;
use uuid::Uuid;

use super::{
    runtime_access_tests::LOGS_PATH,
    support::{
        fixture::Fixture,
        resumable::{MACHINE_PATH, RESUME_PATH, SUSPEND_PATH, observation},
        state::MACHINE_ID,
        wire::Reply,
    },
};

#[tokio::test]
async fn pause_confirms_suspended_after_one_empty_suspend_request() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("running", "idle_auto_pause"));
    let backend = fixture.backend();
    let target = ProviderRef::new(MACHINE_ID);
    let result = backend.pause_sandbox(target.clone()).await;
    assert!(
        matches!(result, Ok(ref machine) if machine.provider_ref == target && machine.state == SandboxState::Paused),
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
            SUSPEND_PATH,
            "/v1/operations/op_fixture-suspend-1?wait=30",
            MACHINE_PATH,
        ]
    );
    assert_eq!(calls[1].method, "POST");
    assert_eq!(calls[1].body, json!({}));
    assert!(
        matches!(calls[1].headers["idempotency-key"].parse::<Uuid>(), Ok(key) if key.get_version_num() == 4)
    );
    let inspected = backend.inspect_sandbox(target).await;
    assert!(
        matches!(inspected, Ok(ref machine) if machine.state == SandboxState::Paused),
        "{inspected:?}"
    );
}

#[tokio::test]
async fn already_paused_machine_needs_only_its_initial_read() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("suspended", "idle_auto_pause"));
    let result = fixture
        .backend()
        .pause_sandbox(ProviderRef::new(MACHINE_ID))
        .await;
    assert!(
        matches!(result, Ok(ref machine) if machine.state == SandboxState::Paused),
        "{result:?}"
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [("GET", MACHINE_PATH)]
    );
}

#[tokio::test]
async fn one_shot_or_unknown_lifetime_rejects_pause_without_mutation() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    for lifetime in ["one_shot", "unrecognized"] {
        fixture.put_machine(observation("running", lifetime));
        let result = backend.pause_sandbox(ProviderRef::new(MACHINE_ID)).await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{result:?}"
        );
    }
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| call.method.as_str())
            .collect::<Vec<_>>(),
        ["GET", "GET"]
    );
}

#[tokio::test]
async fn pause_waits_out_a_stale_suspending_read_after_the_operation() {
    let fixture = Fixture::empty().await;
    let initial = observation("running", "idle_auto_pause");
    fixture.put_machine(initial.clone());
    fixture.reply_once("GET", MACHINE_PATH, Reply::json(200, initial));
    fixture.reply_once(
        "GET",
        MACHINE_PATH,
        Reply::json(200, observation("suspending", "idle_auto_pause")),
    );
    let result = fixture
        .backend()
        .pause_sandbox(ProviderRef::new(MACHINE_ID))
        .await;
    assert!(
        matches!(result, Ok(ref machine) if machine.state == SandboxState::Paused),
        "{result:?}"
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("GET", MACHINE_PATH),
            ("POST", SUSPEND_PATH),
            ("GET", "/v1/operations/op_fixture-suspend-1?wait=30"),
            ("GET", MACHINE_PATH),
            ("GET", MACHINE_PATH),
        ]
    );
}

#[tokio::test]
async fn resume_disables_vault_and_accepts_a_fresh_boot() {
    for preserved in [true, false] {
        let fixture = Fixture::empty().await;
        fixture.put_machine(observation("suspended", "idle_auto_pause"));
        fixture.set_resume_processes_preserved(preserved);
        let target = ProviderRef::new(MACHINE_ID);
        let result = fixture.backend().resume_sandbox(target.clone()).await;
        assert!(
            matches!(result, Ok(ref machine) if machine.provider_ref == target && machine.state == SandboxState::Ready),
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
                "/v1/operations/op_fixture-resume-1?wait=30",
                MACHINE_PATH,
            ]
        );
        assert_eq!(calls[1].method, "POST");
        assert_eq!(calls[1].body, json!({"vault": false}));
        assert!(
            matches!(calls[1].headers["idempotency-key"].parse::<Uuid>(), Ok(key) if key.get_version_num() == 4)
        );
        assert_eq!(
            fixture.machine(MACHINE_ID)["runtime"]["processesPreserved"],
            preserved
        );
    }
}

#[tokio::test]
async fn one_shot_and_unknown_lifetimes_only_verify_a_ready_machine() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    for lifetime in ["one_shot", "unrecognized"] {
        fixture.put_machine(observation("running", lifetime));
        let ready = backend.resume_sandbox(ProviderRef::new(MACHINE_ID)).await;
        assert!(
            matches!(ready, Ok(ref machine) if machine.state == SandboxState::Ready),
            "{ready:?}"
        );
        fixture.put_machine(observation("suspended", lifetime));
        let stopped = backend.resume_sandbox(ProviderRef::new(MACHINE_ID)).await;
        assert!(
            matches!(
                stopped,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed
                })
            ),
            "{stopped:?}"
        );
    }
    let mut missing_deadline = observation("running", "one_shot");
    missing_deadline.as_object_mut().unwrap().remove("deleteAt");
    fixture.put_machine(missing_deadline);
    let result = backend.resume_sandbox(ProviderRef::new(MACHINE_ID)).await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Failed
            })
        ),
        "running without a deadline: {result:?}"
    );
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("GET", MACHINE_PATH),
            ("GET", MACHINE_PATH),
            ("GET", LOGS_PATH),
            ("GET", MACHINE_PATH),
            ("GET", MACHINE_PATH),
            ("GET", MACHINE_PATH),
        ]
    );
}

#[tokio::test]
async fn resume_waits_for_suspension_before_sending_resume() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("suspended", "idle_auto_pause"));
    fixture.reply_once(
        "GET",
        MACHINE_PATH,
        Reply::json(200, observation("suspending", "idle_auto_pause")),
    );
    let result = fixture
        .backend()
        .resume_sandbox(ProviderRef::new(MACHINE_ID))
        .await;
    assert!(
        matches!(result, Ok(ref machine) if machine.state == SandboxState::Ready),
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
            MACHINE_PATH,
            RESUME_PATH,
            "/v1/operations/op_fixture-resume-1?wait=30",
            MACHINE_PATH,
        ]
    );
}

#[tokio::test]
async fn resume_observes_existing_start_or_resume_without_mutation() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("running", "idle_auto_pause"));
    let backend = fixture.backend();
    for state in ["resuming", "starting", "creating", "running"] {
        let mut initial = observation(state, "idle_auto_pause");
        initial["runtime"]["ready"] = json!(false);
        fixture.reply_once("GET", MACHINE_PATH, Reply::json(200, initial));
        let result = backend.resume_sandbox(ProviderRef::new(MACHINE_ID)).await;
        assert!(
            matches!(result, Ok(ref machine) if machine.state == SandboxState::Ready),
            "{state}: {result:?}"
        );
    }
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [("GET", MACHINE_PATH); 8],
    );
}
