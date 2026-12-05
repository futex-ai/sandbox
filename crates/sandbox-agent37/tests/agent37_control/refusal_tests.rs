//! Definitive create refusals and the retry timing supplied by Agent37.

use std::time::Duration;

use sandbox_interface::{
    BillingRefusalReason, Error, SandboxLifecycle, SandboxLifetime, SandboxStartRefusal,
    SandboxStartRetry, TemporaryStartRefusalReason,
};

use super::support::{API_KEY, BACKEND_ID, Fixture, Reply, create_request};

#[tokio::test]
async fn only_documented_create_refusals_prove_no_start() {
    let fixture = Fixture::start().await;
    let retry = SandboxStartRetry::default();
    let at = "Wed, 21 Oct 2026 07:28:00 GMT";
    for (reply, expected) in [
        (
            Reply::error(402, "insufficient_balance"),
            SandboxStartRefusal::Billing {
                reason: BillingRefusalReason::BillingRequired,
            },
        ),
        (
            Reply::error(409, "instance_limit_reached"),
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::AccountConcurrencyLimit,
                retry: retry.clone(),
            },
        ),
        (
            Reply::error(503, "no_capacity").header("Retry-After", "17"),
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::OutOfCapacity,
                retry: SandboxStartRetry {
                    retry_after: Some(Duration::from_secs(17)),
                    next_start_at: None,
                },
            },
        ),
        (
            Reply::error(503, "no_capacity").header("Retry-After", at),
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::OutOfCapacity,
                retry: SandboxStartRetry {
                    retry_after: None,
                    next_start_at: Some("2026-10-21T07:28:00Z".parse().unwrap()),
                },
            },
        ),
    ] {
        fixture.server.reply(reply);
        let error = fixture
            .backend
            .create_sandbox(create_request(SandboxLifetime::IdleAutoPause))
            .await
            .unwrap_err();
        let diagnostics = format!("{error:?} {error}");
        assert!(!diagnostics.contains(API_KEY));
        assert!(!diagnostics.contains("/private-error-path"));
        assert!(
            matches!(
                error, Error::SandboxStartRefused { backend_id, refusal }
                    if backend_id == BACKEND_ID && refusal == expected
            ),
            "{diagnostics}"
        );
    }
    assert_eq!(fixture.server.requests().len(), 4);
    assert!(
        fixture
            .server
            .requests()
            .iter()
            .all(|call| call.method == "POST")
    );
}
