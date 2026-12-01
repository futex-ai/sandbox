//! Definitive create refusals and provider-supplied retry timing.

use std::time::Duration;

use chrono::{DateTime, Utc};
use sandbox_interface::{
    BillingRefusalReason, SandboxStartRefusal, SandboxStartRetry, TemporaryStartRefusalReason,
};

use super::payload::InstaboxProviderError;

/// Returns only typed start refusals.
///
/// No shared refusal type names `template_job_only`, `template_limit`,
/// `spec_not_allowed`, or `template_not_allowed`, so they return `None`: the
/// create stays delivery-ambiguous, and recovery reads run.
pub(super) fn start_refusal(
    status: u16,
    error: &InstaboxProviderError,
    header: Option<&str>,
) -> Option<SandboxStartRefusal> {
    let reason = match (status, error.code.as_str()) {
        (
            _,
            "template_job_only" | "template_limit" | "spec_not_allowed" | "template_not_allowed",
        ) => {
            return None;
        }
        (429, "rate_limited") => TemporaryStartRefusalReason::RateLimited,
        (503, "no_capacity") => TemporaryStartRefusalReason::OutOfCapacity,
        (503, "template_unavailable" | "kernel_unavailable") => {
            TemporaryStartRefusalReason::NoReadyMachine
        }
        (429, "concurrency_limit" | "quota_exceeded") => {
            TemporaryStartRefusalReason::AccountConcurrencyLimit
        }
        (402, "credit_exhausted") => {
            return Some(SandboxStartRefusal::Billing {
                reason: BillingRefusalReason::TrialComputeLimitReached,
            });
        }
        (402, _) => {
            return Some(SandboxStartRefusal::Billing {
                reason: BillingRefusalReason::BillingRequired,
            });
        }
        _ => return None,
    };
    Some(SandboxStartRefusal::Temporary {
        reason,
        retry: retry_timing(error, header),
    })
}

pub(super) fn retry_timing(
    error: &InstaboxProviderError,
    header: Option<&str>,
) -> SandboxStartRetry {
    let seconds = error.retry_after_seconds.or_else(|| {
        let value = header?;
        if value.bytes().all(|byte| byte.is_ascii_digit()) {
            value.parse().ok()
        } else {
            None
        }
    });
    if let Some(seconds) = seconds {
        return SandboxStartRetry {
            retry_after: Some(Duration::from_secs(seconds)),
            next_start_at: None,
        };
    }
    SandboxStartRetry {
        retry_after: None,
        next_start_at: header
            .and_then(|value| DateTime::parse_from_rfc2822(value).ok())
            .map(|value| value.with_timezone(&Utc)),
    }
}
