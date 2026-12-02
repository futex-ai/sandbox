//! Credential-free smoke construction coverage.

use super::{construct, run};

#[test]
fn accepts_placeholder_credentials_without_provider_dispatch() {
    let result = run();
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn rejects_invalid_configuration_before_backend_construction() {
    assert!(construct("http://api.e2b.app", "placeholder-api-key").is_err());
}
