//! The exec plane accepts the flat edge error envelope.

use reqwest::StatusCode;

use super::{Error, Plane, Response, read_failure};

#[test]
fn exec_edge_authorization_uses_code_and_discards_provider_text() {
    let response = Response {
        status: StatusCode::FORBIDDEN,
        body: br#"{"error":"ip_not_allowed","message":"secret-bearing value"}"#.to_vec(),
        retry_after: None,
    };
    let exec_error = read_failure(Plane::Exec, &response);
    assert!(matches!(exec_error, Error::Unauthorized));
    assert!(matches!(
        read_failure(Plane::Control, &response),
        Error::Unavailable
    ));
    assert!(!format!("{exec_error:?} {exec_error}").contains("secret-bearing"));
}
