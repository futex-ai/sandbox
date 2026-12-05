//! Snapshot capture classifies documented refusals from provider error envelopes.

use std::time::Duration;

use sandbox_instabox::InstaboxAdapterError;
use sandbox_interface::{
    BackendSnapshotCreateOutcome, Error, ResourceKind, Result, SandboxSnapshots, SandboxStartRetry,
    SnapshotCaptureRefusal, TemporaryStartRefusalReason,
};
use serde_json::json;

use super::support::{
    fixture::Fixture, requests::snapshot_request, resumable::MACHINE_PATH,
    snapshots::SNAPSHOT_CREATE_PATH, state::provider_error, wire::Reply,
};

#[derive(Debug)]
enum Expected {
    InvalidRequest,
    Unauthorized,
    MissingSource,
    QuotaRefused(SandboxStartRetry),
    DeliveryAmbiguous,
}

#[tokio::test]
async fn snapshot_capture_reports_only_confirmed_refusals_as_typed_errors() {
    let other_replies = [
        (400, Some("bad_request"), Expected::InvalidRequest),
        (401, Some("invalid_key"), Expected::Unauthorized),
        (402, Some("credit_exhausted"), Expected::InvalidRequest),
        (403, Some("missing_scope"), Expected::Unauthorized),
        (404, Some("not_found"), Expected::MissingSource),
        (409, Some("machine_not_running"), Expected::InvalidRequest),
        (409, Some("operation_conflict"), Expected::DeliveryAmbiguous),
        (
            409,
            Some("idempotency_conflict"),
            Expected::DeliveryAmbiguous,
        ),
        (429, Some("rate_limited"), Expected::DeliveryAmbiguous),
        (503, Some("host_unavailable"), Expected::DeliveryAmbiguous),
        (403, None, Expected::DeliveryAmbiguous),
        (429, None, Expected::DeliveryAmbiguous),
    ]
    .map(|(status, code, expected)| {
        let reply = match code {
            Some(code) => provider_error(
                status,
                code,
                matches!(code, "rate_limited" | "host_unavailable"),
                None,
                None,
            ),
            None => Reply::json(status, json!({"message": "fixture rejection"})),
        };
        (status, code, reply, expected)
    });
    let quota_replies = [
        (Some(12), Some("17"), Some(12)),
        (None, Some("17"), Some(17)),
        (None, None, None),
    ]
    .map(|(body, header, expected_delay)| {
        let mut reply = provider_error(429, "quota_exceeded", true, body, None);
        if let Some(header) = header {
            reply
                .headers
                .push(("Retry-After".to_owned(), header.to_owned()));
        }
        (
            429,
            Some("quota_exceeded"),
            reply,
            Expected::QuotaRefused(SandboxStartRetry {
                retry_after: expected_delay.map(Duration::from_secs),
                next_start_at: None,
            }),
        )
    });

    let mut mismatches = Vec::new();
    for (status, code, reply, expected) in other_replies.into_iter().chain(quota_replies) {
        let fixture = Fixture::start().await;
        fixture.reply_once("POST", SNAPSHOT_CREATE_PATH, reply);
        let result = fixture.backend().create_snapshot(snapshot_request()).await;
        if !matches_outcome(&result, &expected) {
            mismatches.push(format!(
                "{status} {code:?}: expected {expected:?}, got {result:?}"
            ));
        }
        assert!(!format!("{result:?}").contains("fixture rejection"));
        assert_eq!(
            fixture
                .captured()
                .iter()
                .map(|call| (call.method.as_str(), call.path.as_str()))
                .collect::<Vec<_>>(),
            [("GET", MACHINE_PATH), ("POST", SNAPSHOT_CREATE_PATH)],
            "{status} {code:?}"
        );
        assert_eq!(fixture.snapshot_count(), 0, "{status} {code:?}");
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

fn matches_outcome(result: &Result<BackendSnapshotCreateOutcome>, expected: &Expected) -> bool {
    let adapter_error = match result {
        Err(Error::Internal(error)) => error.source_ref().downcast_ref::<InstaboxAdapterError>(),
        _ => None,
    };
    match expected {
        Expected::InvalidRequest => {
            matches!(adapter_error, Some(InstaboxAdapterError::InvalidRequest))
        }
        Expected::Unauthorized => matches!(adapter_error, Some(InstaboxAdapterError::Unauthorized)),
        Expected::MissingSource => matches!(
            result,
            Err(Error::NotFound {
                resource: ResourceKind::Sandbox
            })
        ),
        Expected::QuotaRefused(expected) => matches!(
            result,
            Ok(BackendSnapshotCreateOutcome::Refused(SnapshotCaptureRefusal::Temporary {
                reason: TemporaryStartRefusalReason::UnspecifiedAccountQuota,
                retry,
            })) if retry == expected
        ),
        Expected::DeliveryAmbiguous => {
            matches!(result, Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous))
        }
    }
}
