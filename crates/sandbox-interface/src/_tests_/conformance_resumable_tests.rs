//! The resumable probe verifies transitions by inspecting the original sandbox.

use unimock::{MockFn, Unimock, matching};

use crate::{
    BackendSandbox, Error, ProviderRef, SandboxLifecycleMock, SandboxLifetime,
    SandboxResumableLifecycleMock, SandboxState,
};

use super::exercise_resumable_lifecycle;

const IDLE_ID: &str = "resumable";
const ONE_SHOT_ID: &str = "one-shot";

#[tokio::test]
async fn backend_reporting_unverified_pause_fails_the_probe() {
    let lifecycle = Unimock::new((
        SandboxLifecycleMock::create_sandbox
            .each_call(matching!(_))
            .answers(&|_, request| Ok(ready(request.lifetime))),
        SandboxLifecycleMock::recover_sandbox_create
            .each_call(matching!(_))
            .answers(&|_, request| Ok(Some(ready(request.lifetime)))),
        SandboxLifecycleMock::inspect_sandbox
            .each_call(matching!(_))
            .answers(&|_, provider_ref| {
                Ok(BackendSandbox {
                    provider_ref,
                    state: SandboxState::Ready,
                })
            }),
        SandboxLifecycleMock::destroy_sandbox
            .each_call(matching!(_))
            .answers(&|_, _| Ok(())),
    ));
    let resumable = Unimock::new((
        SandboxResumableLifecycleMock::pause_sandbox
            .some_call(matching!((id) if id.as_str() == IDLE_ID))
            .returns(Ok(BackendSandbox {
                provider_ref: ProviderRef::new(IDLE_ID),
                state: SandboxState::Paused,
            })),
        SandboxResumableLifecycleMock::pause_sandbox
            .each_call(matching!((id) if id.as_str() == ONE_SHOT_ID))
            .answers(&|_, _| {
                Err(Error::BackendUnavailable {
                    backend_id: "mock".to_owned(),
                })
            })
            .at_least_times(0),
        SandboxResumableLifecycleMock::resume_sandbox
            .each_call(matching!(_))
            .answers(&|_, provider_ref| {
                Ok(BackendSandbox {
                    provider_ref,
                    state: SandboxState::Ready,
                })
            })
            .at_least_times(0),
    ))
    .no_verify_in_drop();

    let result = exercise_resumable_lifecycle(&lifecycle, &resumable, "general").await;

    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Ready
            })
        ),
        "{result:?}"
    );
}

fn ready(lifetime: SandboxLifetime) -> BackendSandbox {
    let id = match lifetime {
        SandboxLifetime::IdleAutoPause => IDLE_ID,
        SandboxLifetime::OneShot { .. } => ONE_SHOT_ID,
    };
    BackendSandbox {
        provider_ref: ProviderRef::new(id),
        state: SandboxState::Ready,
    }
}
