//! Definitive create and resume refusals with provider-supplied retry timing.

use std::time::Duration;

use chrono::{DateTime, Utc};
use sandbox_interface::{
    BillingRefusalReason, PlanSizeRefusalReason, SandboxStartRefusal, SandboxStartRetry,
    TemporaryStartRefusalReason,
};

use super::payload::InstaboxProviderError;

/// Classifies refusals shared by create and resume.
///
/// A create with `spec_not_allowed` remains delivery-ambiguous until the
/// adapter can classify it from the account and snapshot facts.
pub(super) fn start_refusal(
    status: u16,
    error: &InstaboxProviderError,
    header: Option<&str>,
) -> Option<SandboxStartRefusal> {
    let reason = match (status, error.code.as_str()) {
        (403, "template_job_only" | "template_not_allowed") => return Some(plan_required()),
        (403, "template_limit") => TemporaryStartRefusalReason::TemplateLimit,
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
        (429, "concurrency_limit") => TemporaryStartRefusalReason::AccountConcurrencyLimit,
        (429, "quota_exceeded") => TemporaryStartRefusalReason::UnspecifiedAccountQuota,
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

/// Classifies a refusal of a resume that has no requested size.
pub(super) fn resume_refusal(
    status: u16,
    error: &InstaboxProviderError,
    header: Option<&str>,
) -> Option<SandboxStartRefusal> {
    match (status, error.code.as_str()) {
        (409, "machine_cooldown") => {
            let reason = if error
                .reason
                .as_deref()
                .is_some_and(|reason| reason.starts_with("abuse_"))
            {
                TemporaryStartRefusalReason::AbuseLock
            } else {
                TemporaryStartRefusalReason::RateLimited
            };
            Some(SandboxStartRefusal::Temporary {
                reason,
                retry: retry_timing(error, header),
            })
        }
        (400 | 403, "spec_not_allowed") => Some(plan_required()),
        _ => start_refusal(status, error, header),
    }
}

/// Uses the first status documented for each handled code in the OpenAPI Error schema.
/// A failed operation supplies its retry timing in the error body.
pub(super) fn failed_resume_refusal(error: &InstaboxProviderError) -> Option<SandboxStartRefusal> {
    let status = match error.code.as_str() {
        "spec_not_allowed" => 400,
        "credit_exhausted"
        | "spend_limit_reached"
        | "subscription_required"
        | "payment_method_required"
        | "early_allowance_ended"
        | "payment_failed" => 402,
        "template_not_allowed" | "template_job_only" | "template_limit" => 403,
        "machine_cooldown" => 409,
        "rate_limited" | "concurrency_limit" | "quota_exceeded" => 429,
        "no_capacity" | "template_unavailable" | "kernel_unavailable" => 503,
        _ => return None,
    };
    resume_refusal(status, error, None)
}

fn plan_required() -> SandboxStartRefusal {
    SandboxStartRefusal::PlanSize {
        reason: PlanSizeRefusalReason::PlanRequired,
    }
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
