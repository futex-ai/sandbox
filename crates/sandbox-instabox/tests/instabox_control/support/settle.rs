//! Waits for fake runtime state that a call changes after it returns its result.

use std::time::Duration;

use tokio::time::timeout;

use super::{fixture::Fixture, runtime_state::RuntimeState};

/// Waits until a handled request makes the runtime condition true.
pub(crate) async fn runtime_until(fixture: &Fixture, done: impl Fn(&RuntimeState) -> bool) {
    loop {
        let (finished, handled) = fixture.runtime(|state| (done(state), state.handled.clone()));
        if finished {
            return;
        }
        timeout(Duration::from_secs(10), handled.notified())
            .await
            .expect("the fake runtime did not reach the expected state");
    }
}

/// Waits until the fake has handled the given number of trusted `clean` requests.
pub(crate) async fn cleans(fixture: &Fixture, count: usize) {
    runtime_until(fixture, |state| {
        state
            .actions
            .iter()
            .filter(|action| **action == "clean")
            .count()
            >= count
    })
    .await;
}
