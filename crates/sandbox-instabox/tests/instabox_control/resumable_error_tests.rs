//! Immediate and completed resume failures through the fake provider.

use std::time::Duration;

use sandbox_interface::{
    BackendSandbox, BillingRefusalReason, Error, PlanSizeRefusalReason, ProviderRef, Result,
    SandboxResumableLifecycle, SandboxStartRefusal, SandboxStartRetry, SandboxState,
    TemporaryStartRefusalReason,
    TemporaryStartRefusalReason::{
        AbuseLock, AccountConcurrencyLimit, NoReadyMachine, OutOfCapacity, RateLimited,
        TemplateLimit, UnspecifiedAccountQuota,
    },
};
use serde_json::{Value, json};

use super::support::{
    fixture::Fixture,
    resumable::{MACHINE_PATH, RESUME_PATH, observation},
    state::{MACHINE_ID, operation},
    wire::Reply,
};

#[tokio::test]
async fn resume_cooldown_keeps_body_or_header_retry_timing() {
    let mut mismatches = Vec::new();
    for (qualifier, body, immediate_delay, operation_delay, reason) in [
        (None, Some(12), Some(12), Some(12), RateLimited),
        (None, None, Some(15), None, RateLimited),
        (Some("abuse_cpu"), Some(12), Some(12), Some(12), AbuseLock),
        (Some("abuse_cpu"), None, Some(15), None, AbuseLock),
        (
            Some("extra_starts_daily_cap"),
            None,
            Some(15),
            None,
            RateLimited,
        ),
    ] {
        for (reply, delay) in [
            (ResumeReply::Immediate(409, Some("15")), immediate_delay),
            (ResumeReply::FailedOperation, operation_delay),
        ] {
            let error = operation_error("machine_cooldown", qualifier, body);
            let result = resume_with_error(reply, error).await;
            record_mismatch(
                &mut mismatches,
                &format!("machine_cooldown {qualifier:?} {reply:?} with delay {body:?}"),
                result,
                &temporary(reason, delay),
            );
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn resume_uses_the_shared_start_refusal_classifier() {
    let plan = SandboxStartRefusal::PlanSize {
        reason: PlanSizeRefusalReason::PlanRequired,
    };
    let cases = [
        (
            503,
            &["template_unavailable", "kernel_unavailable"][..],
            Some(7),
            temporary(NoReadyMachine, Some(7)),
        ),
        (
            503,
            &["no_capacity"],
            Some(60),
            temporary(OutOfCapacity, Some(60)),
        ),
        (
            429,
            &["rate_limited"],
            Some(17),
            temporary(RateLimited, Some(17)),
        ),
        (
            429,
            &["concurrency_limit"],
            None,
            temporary(AccountConcurrencyLimit, None),
        ),
        (
            429,
            &["quota_exceeded"],
            Some(18),
            temporary(UnspecifiedAccountQuota, Some(18)),
        ),
        (
            403,
            &["template_limit"],
            Some(23),
            temporary(TemplateLimit, Some(23)),
        ),
        (
            403,
            &["template_not_allowed", "template_job_only"],
            None,
            plan.clone(),
        ),
        (400, &["spec_not_allowed"], None, plan.clone()),
        (
            402,
            &["credit_exhausted"],
            None,
            SandboxStartRefusal::Billing {
                reason: BillingRefusalReason::TrialComputeLimitReached,
            },
        ),
        (
            402,
            &[
                "spend_limit_reached",
                "subscription_required",
                "payment_method_required",
                "early_allowance_ended",
                "payment_failed",
            ],
            None,
            SandboxStartRefusal::Billing {
                reason: BillingRefusalReason::BillingRequired,
            },
        ),
    ];
    let mut mismatches = Vec::new();
    for (status, codes, delay, expected) in cases {
        for code in codes {
            for reply in [
                ResumeReply::Immediate(status, None),
                ResumeReply::FailedOperation,
            ] {
                let result = resume_with_error(reply, operation_error(code, None, delay)).await;
                record_mismatch(
                    &mut mismatches,
                    &format!("{code} {reply:?}"),
                    result,
                    &expected,
                );
            }
        }
    }
    let reply = ResumeReply::Immediate(403, None);
    let result = resume_with_error(reply, operation_error("spec_not_allowed", None, None)).await;
    record_mismatch(
        &mut mismatches,
        "spec_not_allowed Immediate(403)",
        result,
        &plan,
    );

    for code in ["host_unavailable", "future_resume_error"] {
        let result = resume_with_error(
            ResumeReply::FailedOperation,
            operation_error(code, None, Some(60)),
        )
        .await;
        assert!(
            matches!(&result, Err(Error::BackendUnavailable { backend_id }) if backend_id == "fixture-backend"),
            "{code}: {result:?}"
        );
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn resume_restore_failure_reports_failed_state() {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("suspended", "idle_auto_pause"));
    fixture.reply_once(
        "POST",
        RESUME_PATH,
        Reply::json(
            202,
            operation("op_restore", MACHINE_ID, "resume", "running"),
        ),
    );
    let mut failure = operation("op_restore", MACHINE_ID, "resume", "failed");
    failure["error"] = json!({
        "code": "restore_failed", "message": "fixture restore failed", "requestId": "fixture",
        "retryable": false, "operationId": null,
    });
    fixture.script_operation("op_restore", [failure]);
    let result = fixture
        .backend()
        .resume_sandbox(ProviderRef::new(MACHINE_ID))
        .await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Failed
            })
        ),
        "{result:?}"
    );
    assert_eq!(fixture.machine(MACHINE_ID)["state"], "stopped");
}

#[derive(Clone, Copy, Debug)]
enum ResumeReply<'a> {
    Immediate(u16, Option<&'a str>),
    FailedOperation,
}

async fn resume_with_error(reply: ResumeReply<'_>, error: Value) -> Result<BackendSandbox> {
    let fixture = Fixture::empty().await;
    fixture.put_machine(observation("suspended", "idle_auto_pause"));
    let mut expected_calls = vec![("GET", MACHINE_PATH), ("POST", RESUME_PATH)];
    let code = error["code"].as_str().unwrap().to_owned();
    let response = match reply {
        ResumeReply::Immediate(status, header) => {
            let mut response = Reply::json(status, json!({"error": error}));
            if let Some(header) = header {
                response
                    .headers
                    .push(("Retry-After".to_owned(), header.to_owned()));
            }
            response
        }
        ResumeReply::FailedOperation => {
            const ID: &str = "op_refused-resume";
            let mut failed = operation(ID, MACHINE_ID, "resume", "failed");
            failed["error"] = error;
            fixture.script_operation(ID, [failed]);
            expected_calls.push(("GET", "/v1/operations/op_refused-resume?wait=30"));
            Reply::json(202, operation(ID, MACHINE_ID, "resume", "running"))
        }
    };
    fixture.reply_once("POST", RESUME_PATH, response);
    let result = fixture
        .backend()
        .resume_sandbox(ProviderRef::new(MACHINE_ID))
        .await;
    assert_eq!(
        fixture
            .captured()
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        expected_calls,
        "{code} {reply:?}"
    );
    result
}

fn operation_error(code: &str, reason: Option<&str>, delay: Option<u64>) -> Value {
    json!({
        "code": code, "message": "fixture resume refused", "requestId": "fixture-request",
        "retryable": true, "operationId": null, "reason": reason, "retryAfterSeconds": delay,
    })
}

fn temporary(reason: TemporaryStartRefusalReason, delay: Option<u64>) -> SandboxStartRefusal {
    SandboxStartRefusal::Temporary {
        reason,
        retry: SandboxStartRetry {
            retry_after: delay.map(Duration::from_secs),
            next_start_at: None,
        },
    }
}

fn record_mismatch(
    mismatches: &mut Vec<String>,
    context: &str,
    result: Result<BackendSandbox>,
    expected: &SandboxStartRefusal,
) {
    if !matches!(&result, Err(Error::SandboxStartRefused { backend_id, refusal })
        if backend_id == "fixture-backend" && refusal == expected)
    {
        mismatches.push(format!("{context}: expected {expected:?}, got {result:?}"));
    }
}
