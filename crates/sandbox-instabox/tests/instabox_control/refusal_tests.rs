//! Definitive typed start refusals and interim recovery-only provider answers.

use std::time::Duration;

use chrono::{TimeZone, Utc};
use sandbox_interface::{
    BillingRefusalReason, Error, PlanSizeRefusalReason, SandboxLifecycle, SandboxStartRefusal,
    SandboxStartRetry, TemporaryStartRefusalReason,
};

use super::support::{fixture::Fixture, requests::create_request, state::provider_error};

#[tokio::test]
async fn capacity_and_start_limit_codes_keep_their_typed_reasons() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    for (status, code, reason) in [
        (
            429,
            "rate_limited",
            TemporaryStartRefusalReason::RateLimited,
        ),
        (
            503,
            "no_capacity",
            TemporaryStartRefusalReason::OutOfCapacity,
        ),
        (
            503,
            "template_unavailable",
            TemporaryStartRefusalReason::NoReadyMachine,
        ),
        (
            503,
            "kernel_unavailable",
            TemporaryStartRefusalReason::NoReadyMachine,
        ),
        (
            429,
            "concurrency_limit",
            TemporaryStartRefusalReason::AccountConcurrencyLimit,
        ),
        (
            429,
            "quota_exceeded",
            TemporaryStartRefusalReason::UnspecifiedAccountQuota,
        ),
    ] {
        let mut reply = provider_error(status, code, true, Some(12), None);
        reply
            .headers
            .push(("Retry-After".to_owned(), "15".to_owned()));
        fixture.reply_once("POST", "/v1/machines", reply);
        assert_refusal(
            &backend,
            SandboxStartRefusal::Temporary {
                reason,
                retry: SandboxStartRetry {
                    retry_after: Some(Duration::from_secs(12)),
                    next_start_at: None,
                },
            },
        )
        .await;
    }
    assert_eq!(fixture.captured().len(), 6);
    assert_eq!(fixture.machine_count(), 0);
}

#[tokio::test]
async fn retry_timing_uses_zero_seconds_header_or_date_without_defaults() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    for (body_delay, header, expected) in [
        (
            Some(0),
            Some("17"),
            SandboxStartRetry {
                retry_after: Some(Duration::ZERO),
                next_start_at: None,
            },
        ),
        (
            None,
            Some("17"),
            SandboxStartRetry {
                retry_after: Some(Duration::from_secs(17)),
                next_start_at: None,
            },
        ),
        (
            None,
            Some("Sun, 06 Nov 1994 08:49:37 GMT"),
            SandboxStartRetry {
                retry_after: None,
                next_start_at: Some(Utc.with_ymd_and_hms(1994, 11, 6, 8, 49, 37).unwrap()),
            },
        ),
        (None, None, SandboxStartRetry::default()),
        (
            None,
            Some("invalid retry data"),
            SandboxStartRetry::default(),
        ),
    ] {
        let mut reply = provider_error(429, "rate_limited", true, body_delay, None);
        if let Some(value) = header {
            reply
                .headers
                .push(("Retry-After".to_owned(), value.to_owned()));
        }
        fixture.reply_once("POST", "/v1/machines", reply);
        assert_refusal(
            &backend,
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::RateLimited,
                retry: expected,
            },
        )
        .await;
    }
}

#[tokio::test]
async fn payment_status_distinguishes_credit_exhaustion_from_other_billing_refusals() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    for (code, reason) in [
        (
            "credit_exhausted",
            BillingRefusalReason::TrialComputeLimitReached,
        ),
        ("spend_limit_reached", BillingRefusalReason::BillingRequired),
        (
            "subscription_required",
            BillingRefusalReason::BillingRequired,
        ),
        (
            "payment_method_required",
            BillingRefusalReason::BillingRequired,
        ),
        (
            "early_allowance_ended",
            BillingRefusalReason::BillingRequired,
        ),
        ("payment_failed", BillingRefusalReason::BillingRequired),
        ("future_billing_code", BillingRefusalReason::BillingRequired),
    ] {
        fixture.reply_once(
            "POST",
            "/v1/machines",
            provider_error(402, code, false, None, None),
        );
        assert_refusal(&backend, SandboxStartRefusal::Billing { reason }).await;
    }
    assert_eq!(fixture.captured().len(), 7);
}

#[tokio::test]
async fn template_codes_refuse_and_create_spec_codes_stay_recoverable() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let plan = SandboxStartRefusal::PlanSize {
        reason: PlanSizeRefusalReason::PlanRequired,
    };
    let mut mismatches = Vec::new();
    for (code, seconds, expected) in [
        ("template_job_only", None, plan.clone()),
        ("template_not_allowed", None, plan),
        (
            "template_limit",
            Some(21),
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::TemplateLimit,
                retry: SandboxStartRetry {
                    retry_after: Some(Duration::from_secs(21)),
                    next_start_at: None,
                },
            },
        ),
        (
            "template_limit",
            None,
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::TemplateLimit,
                retry: SandboxStartRetry::default(),
            },
        ),
    ] {
        fixture.reply_once(
            "POST",
            "/v1/machines",
            provider_error(403, code, false, seconds, None),
        );
        let result = backend.create_sandbox(create_request()).await;
        if !matches!(&result, Err(Error::SandboxStartRefused { backend_id, refusal })
            if backend_id == "fixture-backend" && refusal == &expected)
        {
            mismatches.push(format!(
                "{code} with delay {seconds:?}: expected {expected:?}, got {result:?}"
            ));
        }
    }
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|row| (row.method.as_str(), row.path.as_str()))
            .collect::<Vec<_>>(),
        [("POST", "/v1/machines"); 4]
    );
    for status in [400, 403, 409] {
        let code = "spec_not_allowed";
        let before = fixture.captured().len();
        fixture.reply_once(
            "POST",
            "/v1/machines",
            provider_error(status, code, false, None, None),
        );
        let request = create_request();
        let failed = backend.create_sandbox(request.clone()).await;
        assert!(
            matches!(failed, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{code}: {failed:?}"
        );
        let recovered = backend.recover_sandbox_create(request).await;
        assert!(matches!(recovered, Ok(None)), "{code}: {recovered:?}");
        let captured = fixture.captured();
        let methods = captured[before..]
            .iter()
            .map(|row| row.method.as_str())
            .collect::<Vec<_>>();
        assert_eq!(methods, ["POST", "GET", "GET"], "{code}");
    }
    assert_eq!(fixture.machine_count(), 0);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

async fn assert_refusal(backend: &dyn SandboxLifecycle, expected: SandboxStartRefusal) {
    let result = backend.create_sandbox(create_request()).await;
    assert!(
        matches!(result, Err(Error::SandboxStartRefused { ref backend_id, ref refusal })
            if backend_id == "fixture-backend" && refusal == &expected),
        "expected {expected:?}, got {result:?}"
    );
}
