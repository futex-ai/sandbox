//! Exact request and backend availability assertions for control tests.

use sandbox_interface::Error;

use super::{BACKEND_ID, Fixture};

/// Checks each captured method and path, in dispatch order.
#[track_caller]
pub(crate) fn assert_requests(fixture: &Fixture, expected: &[(&str, &str)]) {
    let calls = fixture.server.requests();
    let actual: Vec<_> = calls
        .iter()
        .map(|call| (call.method.as_str(), call.path.as_str()))
        .collect();
    assert_eq!(actual, expected);
}

/// Checks the shared retryable failure for this backend.
#[track_caller]
pub(crate) fn assert_unavailable(error: &Error) {
    assert!(
        matches!(error, Error::BackendUnavailable { backend_id } if backend_id == BACKEND_ID),
        "{error:?}"
    );
}
