//! Resume fences and the shared Boat start refusal mappings.

use std::time::Duration;

use chrono::{TimeZone, Utc};
use sandbox_interface::{
    BillingRefusalReason::{BillingRequired, TeamMemberCapReached, TrialComputeLimitReached},
    Error,
    PlanSizeRefusalReason::{PlanRequired, TrialSizeNotAllowed},
    ProviderRef, SandboxResumableLifecycle, SandboxStartRefusal, SandboxStartRetry, SandboxState,
    TemporaryStartRefusalReason::{
        AccountConcurrencyLimit, MemberConcurrencyLimit, NoReadyMachine, OutOfCapacity, RateLimited,
    },
};
use serde_json::{Value, json};

use super::{
    access_gate_tests::{put_sandbox, sandbox_path},
    support::{
        fixture::Fixture,
        resumable_fixture::{archived_sandbox, assert_no_unsafe_requests},
        state::{CAPTURE_SOURCE, Override, error},
        wire::Reply,
    },
};

#[tokio::test]
async fn resume_maps_boat_conflicts_and_fences_local_stop_and_expired_data() {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, archived_sandbox());
    for (code, expected) in [
        ("sandbox_stopping", SandboxState::Destroying),
        ("snapshot_data_expired", SandboxState::Destroyed),
    ] {
        set_resume_reply(&fixture, error(409, code));
        let result = fixture
            .backend
            .resume_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;
        assert!(
            matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
            "{code}: {result:?}"
        );
    }
    for (row, expected) in [
        (
            archived_with("state", json!("archiving")),
            SandboxState::Destroying,
        ),
        (
            archived_with("dataExpiredAt", json!("2026-11-28T13:00:00Z")),
            SandboxState::Destroyed,
        ),
        (
            archived_with("snapshots", json!(false)),
            SandboxState::Failed,
        ),
    ] {
        put_sandbox(&fixture, row);
        let result = fixture
            .backend
            .resume_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;
        assert!(
            matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
            "{expected:?}: {result:?}"
        );
    }
    let calls = fixture.captured();
    assert_eq!(
        calls
            .iter()
            .map(|call| call.method.as_str())
            .collect::<Vec<_>>(),
        [
            "GET", "GET", "POST", "GET", "GET", "POST", "GET", "GET", "GET"
        ]
    );
    assert_no_unsafe_requests(&calls);
}

#[tokio::test]
async fn resume_preserves_all_start_refusals_and_retry_timing() {
    let fixture = Fixture::start().await;
    put_sandbox(&fixture, archived_sandbox());
    let retry = SandboxStartRetry {
        retry_after: Some(Duration::from_secs(17)),
        next_start_at: Some(
            Utc.with_ymd_and_hms(2026, 11, 28, 19, 1, 10)
                .single()
                .unwrap(),
        ),
    };
    let temporary = |reason| SandboxStartRefusal::Temporary {
        reason,
        retry: retry.clone(),
    };
    let plan = |reason| SandboxStartRefusal::PlanSize { reason };
    let billing = |reason| SandboxStartRefusal::Billing { reason };
    let cases = [
        (429, "rate_limited", temporary(RateLimited)),
        (429, "limit_reached", temporary(AccountConcurrencyLimit)),
        (
            429,
            "member_limit_reached",
            temporary(MemberConcurrencyLimit),
        ),
        (503, "no_ready_machine", temporary(NoReadyMachine)),
        (503, "out_of_capacity", temporary(OutOfCapacity)),
        (403, "machine_class_plan_required", plan(PlanRequired)),
        (
            403,
            "trial_machine_class_not_allowed",
            plan(TrialSizeNotAllowed),
        ),
        (402, "billing_required", billing(BillingRequired)),
        (
            402,
            "team_member_cap_reached",
            billing(TeamMemberCapReached),
        ),
        (
            429,
            "trial_compute_limit_reached",
            billing(TrialComputeLimitReached),
        ),
        (
            400,
            "trial_auto_stop_required",
            SandboxStartRefusal::TrialAutoStopRequired,
        ),
    ];
    let count = cases.len();
    for (http_status, code, expected) in cases {
        let mut reply = Reply::json(
            http_status,
            json!({
                "ok":false,"type":"sandbox.error","status":http_status,"code":code,
                "error":{"status":http_status,"code":code,"details":{"nextStartAt":"2026-11-28T19:01:10Z"}}
            }),
        );
        reply
            .headers
            .push(("Retry-After".to_owned(), "17".to_owned()));
        set_resume_reply(&fixture, reply);
        let result = fixture
            .backend
            .resume_sandbox(ProviderRef::new(CAPTURE_SOURCE))
            .await;
        assert!(
            matches!(result, Err(Error::SandboxStartRefused { ref backend_id, ref refusal })
            if backend_id == "boat" && *refusal == expected),
            "{code}: {result:?}"
        );
    }
    let calls = fixture.captured();
    assert_eq!(calls.len(), 3 * count);
    for calls in calls.chunks_exact(3) {
        assert_eq!(calls[0].method, "GET");
        assert_eq!(calls[1].method, "GET");
        assert_eq!(calls[2].method, "POST");
        assert!(calls[2].path.ends_with("/resume"));
    }
    assert_no_unsafe_requests(&calls);
}

fn archived_with(field: &str, value: Value) -> Value {
    let mut row = archived_sandbox();
    row[field] = value;
    row
}

fn set_resume_reply(fixture: &Fixture, reply: Reply) {
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "POST".to_owned(),
        path: format!("{}/resume", sandbox_path()),
        reply,
    });
}
