//! Initial suspension observations before pause can send a mutation.

use sandbox_interface::{ProviderRef, SandboxResumableLifecycle, SandboxState};

use super::support::{
    fixture::Fixture,
    resumable::{MACHINE_PATH, SUSPEND_PATH, observation},
    state::MACHINE_ID,
    wire::Reply,
};

#[tokio::test]
async fn pause_waits_for_initial_suspension_to_finish_without_sending_suspend() {
    let fixture = with_initial_suspending_read("suspended").await;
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
        [("GET", MACHINE_PATH), ("GET", MACHINE_PATH)]
    );
}

#[tokio::test]
async fn pause_sends_one_suspend_when_initial_suspension_settles_to_running() {
    let fixture = with_initial_suspending_read("running").await;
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
            ("GET", MACHINE_PATH),
            ("POST", SUSPEND_PATH),
            ("GET", "/v1/operations/op_fixture-suspend-1?wait=30"),
            ("GET", MACHINE_PATH),
        ]
    );
}

async fn with_initial_suspending_read(settled_state: &str) -> Fixture {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation(settled_state, "idle_auto_pause"));
    fixture.reply_once(
        "GET",
        MACHINE_PATH,
        Reply::json(200, observation("suspending", "idle_auto_pause")),
    );
    fixture
}
