//! Conformance waits for the recovered sandbox and retains it for cleanup.

use std::time::Duration;

use unimock::{MockFn, Unimock, matching};
use uuid::Uuid;

use crate::{
    BackendSandbox, Error, ProviderRef, ResourceOwner, Result, SandboxLifecycleMock,
    SandboxLifetime, SandboxState,
    conformance::sandbox_request,
    conformance_resources::{ConformanceResources, RecoverySleeperMock},
};

const ID: &str = "provisioning-sandbox";

#[tokio::test]
async fn recovered_creating_sandbox_waits_for_the_same_id_to_be_ready() {
    check_inspection(SandboxState::Ready, |result| {
        assert_eq!(result.unwrap(), sandbox(SandboxState::Ready));
    })
    .await;
}

#[tokio::test]
async fn recovered_creating_sandbox_returns_a_conflict_if_it_fails() {
    check_inspection(SandboxState::Failed, |result| {
        assert!(
            matches!(
                result,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed
                })
            ),
            "expected the inspected Failed state, got {result:?}"
        );
    })
    .await;
}

async fn check_inspection(
    inspected: SandboxState,
    check_result: impl FnOnce(Result<BackendSandbox>),
) {
    let lifecycle = Unimock::new((
        SandboxLifecycleMock::create_sandbox
            .next_call(matching!(_))
            .returns(Ok(sandbox(SandboxState::Creating))),
        SandboxLifecycleMock::recover_sandbox_create
            .next_call(matching!(_))
            .returns(Ok(Some(sandbox(SandboxState::Creating)))),
        SandboxLifecycleMock::inspect_sandbox
            .next_call(matching!((id) if id.as_str() == ID))
            .returns(Ok(sandbox(inspected))),
        SandboxLifecycleMock::destroy_sandbox
            .next_call(matching!((id) if id.as_str() == ID))
            .returns(Ok(())),
    ));
    let sleeper = Unimock::new(
        RecoverySleeperMock::sleep
            .next_call(matching!(_))
            .answers(&|_, delay| assert_eq!(delay, Duration::from_secs(1))),
    );
    let request = sandbox_request(
        ResourceOwner::platform(Uuid::nil()),
        "general",
        None,
        SandboxLifetime::IdleAutoPause,
    );
    let mut resources = ConformanceResources::new(&sleeper);
    check_result(resources.create_sandbox(&lifecycle, request).await);
    resources.cleanup().await.unwrap();
}

fn sandbox(state: SandboxState) -> BackendSandbox {
    BackendSandbox {
        provider_ref: ProviderRef::new(ID),
        state,
    }
}
