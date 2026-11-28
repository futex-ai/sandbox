//! Runs the independent resumable lifecycle probe against local Boat routes.

use sandbox_interface::{Error, ResourceKind, conformance::exercise_resumable_lifecycle};

use super::support::{
    fixture::Fixture,
    resumable_fixture::{assert_no_unsafe_requests, with_virtual_time},
    state::{CAPTURE_SOURCE, Override, error},
};

const FIRST_SANDBOX: &str = "/api/v1/sandboxes/bx_22222222";
const SECOND_SANDBOX: &str = "/api/v1/sandboxes/bx_22222223";

#[tokio::test(start_paused = true)]
async fn shared_resumable_probe_preserves_identity_and_cleans_up_both_lifetimes() {
    let fixture = Fixture::start().await;
    fixture.state.lock().unwrap().resumable.stop_pending_reads = Some(0);
    let backend = with_virtual_time(&fixture);
    exercise_resumable_lifecycle(&backend, &backend, "general")
        .await
        .unwrap();
    assert_cleanup(&fixture);
    let mutations = fixture
        .captured()
        .into_iter()
        .filter(|call| call.method == "POST")
        .map(|call| call.path)
        .collect::<Vec<_>>();
    assert_eq!(
        mutations,
        [
            "/api/v1/sandboxes".to_owned(),
            format!("{FIRST_SANDBOX}/stop"),
            format!("{FIRST_SANDBOX}/resume"),
            "/api/v1/sandboxes".to_owned(),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn shared_resumable_probe_cleans_up_both_sandboxes_on_verification_failure() {
    let fixture = Fixture::start().await;
    {
        let mut state = fixture.state.lock().unwrap();
        state.resumable.stop_pending_reads = Some(0);
        state.overrides.push_back(Override {
            method: "GET".to_owned(),
            path: SECOND_SANDBOX.to_owned(),
            reply: error(404, "not_found"),
        });
    }
    let backend = with_virtual_time(&fixture);
    let result = exercise_resumable_lifecycle(&backend, &backend, "general").await;
    assert!(
        matches!(
            result,
            Err(Error::NotFound {
                resource: ResourceKind::Sandbox
            })
        ),
        "{result:?}"
    );
    assert_cleanup(&fixture);
}

fn assert_cleanup(fixture: &Fixture) {
    let state = fixture.state.lock().unwrap();
    assert_eq!(
        state
            .sandboxes
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [CAPTURE_SOURCE]
    );
    let mut deletions = state
        .requests
        .iter()
        .filter(|call| call.method == "DELETE")
        .map(|call| call.path.as_str())
        .collect::<Vec<_>>();
    deletions.sort_unstable();
    assert_eq!(deletions, [FIRST_SANDBOX, SECOND_SANDBOX]);
    assert_no_unsafe_requests(&state.requests);
}
