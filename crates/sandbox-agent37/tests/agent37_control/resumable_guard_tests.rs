//! Lifetime, state, and failure fences for instance power operations.

use std::{task::Poll, time::Duration};

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{
    BillingRefusalReason, Error, ProviderRef, ResourceKind, SandboxResumableLifecycle,
    SandboxStartRefusal, SandboxStartRetry, SandboxState, TemporaryStartRefusalReason,
};
use serde_json::json;
use tokio::time::{advance, sleep};

use super::{
    create_tests::assert_adapter_error,
    resumable_transition_tests::{ID, SLEEP, START, change, provider_ref, read, row, sandbox},
    support::{
        API_KEY, BACKEND_ID, CREATED, Fixture, Reply,
        assertions::{assert_requests, assert_unavailable},
        config, manual_time_from_start,
    },
};

#[tokio::test]
async fn pause_refuses_unproven_lifetimes_and_conflicting_states_before_sleep() {
    let fixture = Fixture::start().await;
    for lifetime in [json!("one_shot"), json!("unknown")] {
        let mut instance = row("running");
        instance["metadata"]["sandbox_lifetime"] = lifetime;
        instance["metadata"]["sandbox_one_shot_seconds"] = json!("60");
        fixture.server.reply(Reply::json(200, instance));
        let result = fixture.backend.pause_sandbox(provider_ref()).await;
        assert_unavailable(&result.unwrap_err());
    }
    let conflicts = [
        ("failed", SandboxState::Failed),
        ("provisioning", SandboxState::Creating),
        ("starting", SandboxState::Creating),
        ("restarting", SandboxState::Creating),
        ("updating", SandboxState::Creating),
        ("deleting", SandboxState::Destroying),
        ("deleted", SandboxState::Destroyed),
        ("running", SandboxState::Failed),
    ];
    for (status, expected) in conflicts {
        let mut instance = row(status);
        if status == "running" {
            instance["idle_timeout_seconds"] = json!(901);
        }
        fixture.server.reply(Reply::json(200, instance));
        let result = fixture.backend.pause_sandbox(provider_ref()).await;
        assert!(
            matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
            "{status}: {result:?}"
        );
    }
    assert_requests(&fixture, &vec![("GET", ID); 2 + conflicts.len()]);
    assert!(fixture.pacer.waits().is_empty());
}

#[tokio::test]
async fn resume_preserves_billing_capacity_concurrency_and_retry_timing() {
    let fixture = Fixture::start().await;
    for (reply, expected) in [
        (
            Reply::error(402, "insufficient_balance"),
            SandboxStartRefusal::Billing {
                reason: BillingRefusalReason::BillingRequired,
            },
        ),
        (
            Reply::error(409, "instance_limit_reached").header("Retry-After", "17"),
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::AccountConcurrencyLimit,
                retry: SandboxStartRetry {
                    retry_after: Some(Duration::from_secs(17)),
                    next_start_at: None,
                },
            },
        ),
        (
            Reply::error(409, "capacity_unavailable")
                .header("Retry-After", "Wed, 21 Oct 2026 07:28:00 GMT"),
            SandboxStartRefusal::Temporary {
                reason: TemporaryStartRefusalReason::OutOfCapacity,
                retry: SandboxStartRetry {
                    retry_after: None,
                    next_start_at: Some("2026-10-21T07:28:00Z".parse().unwrap()),
                },
            },
        ),
    ] {
        fixture.server.reply(read("stopped"));
        fixture.server.reply(reply);
        let result = fixture.backend.resume_sandbox(provider_ref()).await;
        assert!(
            matches!(result, Err(Error::SandboxStartRefused { ref backend_id, ref refusal })
            if backend_id == BACKEND_ID && *refusal == expected),
            "{result:?}"
        );
    }
    assert_requests(&fixture, &[("GET", ID), ("POST", START)].repeat(3));
    assert!(fixture.pacer.waits().is_empty());
}

#[tokio::test]
async fn resume_only_reads_one_shot_or_unknown_lifetimes_and_keeps_the_deadline() {
    for (lifetime, status, now, expected) in [
        ("one_shot", "running", CREATED + 59, SandboxState::Ready),
        ("one_shot", "sleeping", CREATED + 59, SandboxState::Failed),
        (
            "one_shot",
            "sleeping",
            CREATED + 60,
            SandboxState::Destroying,
        ),
        ("unknown", "running", CREATED + 60, SandboxState::Ready),
        ("unknown", "sleeping", CREATED + 60, SandboxState::Paused),
    ] {
        let fixture = Fixture::with_config(config(), now).await;
        let mut instance = row(status);
        instance["metadata"]
            .as_object_mut()
            .unwrap()
            .remove("sandbox_settings");
        instance["metadata"]["sandbox_lifetime"] = json!(lifetime);
        instance["metadata"]["sandbox_one_shot_seconds"] = json!("60");
        fixture.server.reply(Reply::json(200, instance));
        let result = fixture.backend.resume_sandbox(provider_ref()).await;
        if expected == SandboxState::Ready {
            assert_eq!(result.unwrap(), sandbox(SandboxState::Ready));
        } else {
            assert!(
                matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
                "{lifetime} {status} at {now}: {result:?}"
            );
        }
        assert_requests(&fixture, &[("GET", ID)]);
        assert!(fixture.pacer.waits().is_empty());
    }
}

#[tokio::test]
async fn unsettled_pause_and_resume_stop_after_150_recorded_waits() {
    for (route, status) in [(SLEEP, "stopping"), (START, "starting")] {
        let fixture = Fixture::start().await;
        for _ in 0..152 {
            fixture.server.reply(read(status));
        }
        let result = change(&fixture, route).await;
        assert_unavailable(&result.unwrap_err());
        assert_eq!(fixture.pacer.waits().len(), 150);
        assert_eq!(fixture.pacer.waits(), [Duration::from_secs(2); 150]);
        assert_requests(&fixture, &[("GET", ID); 151]);
    }
}

#[tokio::test(start_paused = true)]
async fn pause_and_resume_expire_at_300_seconds_during_a_held_wait() {
    manual_time_from_start(async {
        for (route, status) in [(SLEEP, "stopping"), (START, "starting")] {
            let fixture = Fixture::start().await;
            fixture.server.reply(read(status));
            let held = fixture.pacer.hold_waits();
            let deadline_tick = sleep(Duration::from_secs(300));
            let operation = change(&fixture, route);
            tokio::pin!(operation);
            let waiting = async {
                fixture.server.wait_requests(1).await;
                held.notified().await;
            };
            tokio::select! {
                result = &mut operation => panic!("{route} settled before the held wait: {result:?}"),
                () = waiting => {}
            }

            advance(Duration::from_millis(299_999)).await;
            assert!(futures_util::poll!(&mut operation).is_pending(), "{route} settled before 300 seconds");
            advance(Duration::from_millis(1)).await;
            // Let the timer driver process the deadline before polling the operation.
            deadline_tick.await;
            let result = futures_util::poll!(&mut operation);
            assert!(matches!(result, Poll::Ready(Err(Error::BackendUnavailable { ref backend_id })) if backend_id == BACKEND_ID), "{route} at 300 seconds: {result:?}");
            assert_eq!(fixture.pacer.waits(), [Duration::from_secs(2)]);
            assert_requests(&fixture, &[("GET", ID)]);
        }
    })
    .await;
}

#[tokio::test]
async fn power_read_and_mutation_failures_keep_typed_errors_and_redact_provider_text() {
    const MESSAGE: &str = "private-provider-message";
    const DETAIL: &str = "/private-error-path";
    for (route, status) in [(SLEEP, "running"), (START, "sleeping")] {
        let fixture = Fixture::start().await;
        for during_mutation in [false, true] {
            if during_mutation {
                fixture.server.reply(read(status));
            }
            fixture.server.reply(Reply::error(404, "not_found"));
            let result = change(&fixture, route).await;
            assert!(
                matches!(
                    result,
                    Err(Error::NotFound {
                        resource: ResourceKind::Sandbox
                    })
                ),
                "{result:?}"
            );
        }
        for during_mutation in [false, true] {
            if during_mutation {
                fixture.server.reply(read(status));
            }
            fixture.server.reply(Reply::json(502, json!({
                "error": {"code": "provisioning_failed", "message": format!("{MESSAGE} {API_KEY}"), "detail": DETAIL}
            })));
            let error = change(&fixture, route).await.unwrap_err();
            let diagnostics = format!("{error:?} {error}");
            assert!(!diagnostics.contains(API_KEY));
            assert!(!diagnostics.contains(MESSAGE));
            assert!(!diagnostics.contains(DETAIL));
            assert_unavailable(&error);
        }
        assert_requests(
            &fixture,
            &[("GET", ID), ("GET", ID), ("POST", route)].repeat(2),
        );
        assert!(fixture.pacer.waits().is_empty());
    }
}

#[tokio::test]
async fn power_operations_reject_invalid_instance_refs_before_access() {
    let fixture = Fixture::start().await;
    let invalid = ProviderRef::new("../wrong");
    for result in [
        fixture.backend.pause_sandbox(invalid.clone()).await,
        fixture.backend.resume_sandbox(invalid).await,
    ] {
        assert_adapter_error(&result.unwrap_err(), |error| {
            matches!(error, Agent37AdapterError::InvalidInstanceId)
        });
    }
    assert_requests(&fixture, &[]);
}
