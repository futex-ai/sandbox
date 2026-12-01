//! Snapshot capture classifies documented refusals from provider error envelopes.

use sandbox_instabox::InstaboxAdapterError;
use sandbox_interface::{
    BackendSnapshotCreateOutcome, Error, ResourceKind, Result, SandboxSnapshots,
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
    AccountQuotaExceeded,
    DeliveryAmbiguous,
}

#[tokio::test]
async fn snapshot_capture_reports_only_confirmed_refusals_as_typed_errors() {
    for (status, code, expected) in [
        (400, Some("bad_request"), Expected::InvalidRequest),
        (401, Some("invalid_key"), Expected::Unauthorized),
        (402, Some("credit_exhausted"), Expected::InvalidRequest),
        (403, Some("missing_scope"), Expected::Unauthorized),
        (404, Some("not_found"), Expected::MissingSource),
        (409, Some("machine_not_running"), Expected::InvalidRequest),
        (429, Some("quota_exceeded"), Expected::AccountQuotaExceeded),
        (409, Some("operation_conflict"), Expected::DeliveryAmbiguous),
        (
            409,
            Some("idempotency_conflict"),
            Expected::DeliveryAmbiguous,
        ),
        (429, Some("rate_limited"), Expected::DeliveryAmbiguous),
        (503, Some("host_unavailable"), Expected::DeliveryAmbiguous),
        (403, None, Expected::DeliveryAmbiguous),
    ] {
        let fixture = Fixture::start().await;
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
        fixture.reply_once("POST", SNAPSHOT_CREATE_PATH, reply);
        let result = fixture.backend().create_snapshot(snapshot_request()).await;
        assert!(
            matches_outcome(&result, &expected),
            "{status} {code:?}: expected {expected:?}, got {result:?}"
        );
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
        Expected::AccountQuotaExceeded => matches!(
            adapter_error,
            Some(InstaboxAdapterError::AccountQuotaExceeded)
        ),
        Expected::DeliveryAmbiguous => {
            matches!(result, Ok(BackendSnapshotCreateOutcome::DeliveryAmbiguous))
        }
    }
}
