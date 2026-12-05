//! Image conformance snapshot-recovery regressions.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use chrono::{TimeZone, Utc};
use unimock::{MockFn, Unimock, matching};
use uuid::Uuid;

use crate::{
    BackendCreateSnapshotRequest, BackendPreparedImage, BackendSandbox, BackendSnapshot,
    BackendSnapshotCreateOutcome, BackendSnapshotInventory, BackendSnapshotRecovery, Error,
    OperationId, ProviderRef, RetainedSandboxRef, SandboxImagePreparationMock,
    SandboxLifecycleMock, SandboxSnapshotsMock, SandboxStartRetry, SandboxState,
    SnapshotCaptureRefusal, SnapshotId, SnapshotState, TemporaryStartRefusalReason,
    conformance_resources::{ConformanceResources, RecoverySleeperMock},
};

use super::exercise;

#[tokio::test]
async fn refused_snapshot_keeps_retry_timing_and_never_recovers() {
    let creates = Arc::new(AtomicUsize::new(0));
    let recoveries = Arc::new(AtomicUsize::new(0));
    let backend = Unimock::new((
        SandboxSnapshotsMock::create_snapshot
            .some_call(matching!(_))
            .answers_arc({
                let creates = creates.clone();
                Arc::new(move |_, _| {
                    creates.fetch_add(1, Ordering::Relaxed);
                    Ok(BackendSnapshotCreateOutcome::Refused(
                        SnapshotCaptureRefusal::Temporary {
                            reason: TemporaryStartRefusalReason::UnspecifiedAccountQuota,
                            retry: SandboxStartRetry {
                                retry_after: Some(Duration::from_secs(17)),
                                next_start_at: Some(
                                    Utc.with_ymd_and_hms(2026, 12, 3, 12, 0, 17).unwrap(),
                                ),
                            },
                        },
                    ))
                })
            }),
        SandboxSnapshotsMock::recover_snapshot_create
            .each_call(matching!(_))
            .answers_arc({
                let recoveries = recoveries.clone();
                Arc::new(move |_, _| {
                    recoveries.fetch_add(1, Ordering::Relaxed);
                    Ok(BackendSnapshotRecovery::ReconciliationRequired)
                })
            })
            .at_least_times(0),
    ))
    .no_verify_in_drop();
    let sleeper = Unimock::new(());
    let mut resources = ConformanceResources::new(&sleeper);

    let outcome = resources
        .create_snapshot(&backend, snapshot_request())
        .await;
    let cleanup = resources.cleanup().await;

    assert!(
        matches!(
            &outcome,
            Err(Error::SnapshotCaptureRefused(SnapshotCaptureRefusal::Temporary {
                reason: TemporaryStartRefusalReason::UnspecifiedAccountQuota,
                retry,
            })) if retry.retry_after == Some(Duration::from_secs(17))
                && retry.next_start_at == Some(Utc.with_ymd_and_hms(2026, 12, 3, 12, 0, 17).unwrap())
        ),
        "expected the typed capture refusal, got {outcome:?}"
    );
    assert_eq!(creates.load(Ordering::Relaxed), 1);
    assert_eq!(recoveries.load(Ordering::Relaxed), 0);
    cleanup.expect("a refused capture has no resource to clean");
}

#[tokio::test]
async fn snapshots_from_before_inventory_are_rejected_and_never_deleted() {
    let mut mismatches = Vec::new();
    for (case, create_returns_existing, first_recovered, expected_recoveries) in [
        ("create", true, None, 1),
        ("recovery", false, Some(0), 2),
        ("cleanup", false, Some(1), 2),
    ] {
        let creates = Arc::new(AtomicUsize::new(0));
        let recoveries = Arc::new(AtomicUsize::new(0));
        let deletions = Arc::new(AtomicUsize::new(0));
        let backend = Unimock::new((
            SandboxSnapshotsMock::create_snapshot
                .some_call(matching!(_))
                .answers_arc({
                    let creates = creates.clone();
                    Arc::new(move |_, _| {
                        creates.fetch_add(1, Ordering::Relaxed);
                        Ok(if create_returns_existing {
                            BackendSnapshotCreateOutcome::Created(snapshot())
                        } else {
                            BackendSnapshotCreateOutcome::InProgress
                        })
                    })
                }),
            SandboxSnapshotsMock::recover_snapshot_create
                .each_call(matching!(_))
                .answers_arc({
                    let recoveries = recoveries.clone();
                    Arc::new(move |_, _| {
                        let call = recoveries.fetch_add(1, Ordering::Relaxed);
                        Ok(if first_recovered.is_some_and(|first| call >= first) {
                            BackendSnapshotRecovery::Recovered(snapshot())
                        } else {
                            BackendSnapshotRecovery::ReconciliationRequired
                        })
                    })
                }),
            SandboxSnapshotsMock::delete_snapshot
                .each_call(matching!(_))
                .answers_arc({
                    let deletions = deletions.clone();
                    Arc::new(move |_, _| {
                        deletions.fetch_add(1, Ordering::Relaxed);
                        Ok(())
                    })
                })
                .at_least_times(0),
        ))
        .no_verify_in_drop();
        let sleeper = Unimock::new(());
        let mut resources = ConformanceResources::new(&sleeper);
        let mut request = snapshot_request();
        request
            .before
            .snapshots
            .push(ProviderRef::new("prepared-image"));
        let outcome = resources.create_snapshot(&backend, request).await;
        let cleanup = resources.cleanup().await;
        let creates = creates.load(Ordering::Relaxed);
        let recoveries = recoveries.load(Ordering::Relaxed);
        let deletions = deletions.load(Ordering::Relaxed);
        if !matches!(
            outcome,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ) || !matches!(
            cleanup,
            Err(Error::SnapshotReconciliationRequired {
                retained_sandbox: None
            })
        ) || creates != 1
            || recoveries != expected_recoveries
            || deletions != 0
        {
            mismatches.push(format!("{case}: outcome {outcome:?}, cleanup {cleanup:?}, {creates} creates, {recoveries} recoveries, {deletions} deletes"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[tokio::test]
async fn in_progress_snapshot_recovers_and_optional_diagnostics_cleanup() {
    let backend = backend(BackendSnapshotCreateOutcome::InProgress, None);
    exercise(&backend, &backend, &backend, "test", Uuid::now_v7())
        .await
        .expect("in-progress image snapshot should recover");
}

#[tokio::test]
async fn ambiguous_snapshot_recovers_without_replaying_preparation() {
    let backend = backend(BackendSnapshotCreateOutcome::DeliveryAmbiguous, None);
    exercise(&backend, &backend, &backend, "test", Uuid::now_v7())
        .await
        .expect("ambiguous image snapshot should recover");
}

#[tokio::test]
async fn omitted_retained_source_diagnostic_is_valid_and_cleanup_still_runs() {
    let backend = backend(BackendSnapshotCreateOutcome::DeliveryAmbiguous, None);
    exercise(&backend, &backend, &backend, "test", Uuid::now_v7())
        .await
        .expect("the caller-known source should not require duplicate diagnostics");
}

#[tokio::test]
async fn in_progress_recovery_waits_one_second_before_each_retry() {
    let backend = Unimock::new((
        SandboxSnapshotsMock::create_snapshot
            .next_call(matching!(_))
            .returns(Ok(BackendSnapshotCreateOutcome::InProgress)),
        SandboxSnapshotsMock::recover_snapshot_create
            .next_call(matching!(_))
            .returns(Ok(BackendSnapshotRecovery::InProgress)),
        SandboxSnapshotsMock::recover_snapshot_create
            .next_call(matching!(_))
            .returns(Ok(BackendSnapshotRecovery::InProgress)),
        SandboxSnapshotsMock::recover_snapshot_create
            .next_call(matching!(_))
            .returns(Ok(BackendSnapshotRecovery::Recovered(snapshot()))),
    ));
    let sleeper = Unimock::new((
        RecoverySleeperMock::sleep
            .next_call(matching!(_))
            .answers(&|_, duration| assert_eq!(duration, Duration::from_secs(1))),
        RecoverySleeperMock::sleep
            .next_call(matching!(_))
            .answers(&|_, duration| assert_eq!(duration, Duration::from_secs(1))),
    ));

    let mut resources = ConformanceResources::new(&sleeper);
    let recovered = resources
        .create_snapshot(&backend, snapshot_request())
        .await
        .expect("snapshot should recover after paced retries");

    assert_eq!(recovered, snapshot());
}

fn backend(
    snapshot_outcome: BackendSnapshotCreateOutcome,
    retained_sandbox: Option<RetainedSandboxRef>,
) -> Unimock {
    Unimock::new((
        SandboxLifecycleMock::create_sandbox
            .next_call(matching!(_))
            .returns(Ok(sandbox("prepared-source"))),
        SandboxLifecycleMock::recover_sandbox_create
            .next_call(matching!(_))
            .returns(Ok(Some(sandbox("prepared-source")))),
        SandboxImagePreparationMock::prepare_image
            .next_call(matching!(_))
            .returns(Ok(BackendPreparedImage {
                source_provider_ref: ProviderRef::new("prepared-source"),
                size_bytes: 4096,
            })),
        SandboxSnapshotsMock::snapshot_inventory
            .next_call(matching!(_, _))
            .returns(Ok(BackendSnapshotInventory::default())),
        SandboxSnapshotsMock::create_snapshot
            .next_call(matching!(_))
            .returns(Ok(snapshot_outcome)),
        SandboxSnapshotsMock::recover_snapshot_create
            .each_call(matching!(_))
            .answers(&|_, _| Ok(BackendSnapshotRecovery::Recovered(snapshot())))
            .at_least_times(0),
        SandboxLifecycleMock::create_sandbox
            .next_call(matching!(_))
            .returns(Ok(sandbox("failed-source"))),
        SandboxLifecycleMock::recover_sandbox_create
            .next_call(matching!(_))
            .returns(Ok(Some(sandbox("failed-source")))),
        SandboxImagePreparationMock::prepare_image
            .next_call(matching!(_))
            .returns(Err(Error::ImageSetupFailed {
                command: None,
                retained_sandbox,
            })),
        SandboxSnapshotsMock::delete_snapshot
            .next_call(matching!(_))
            .returns(Ok(())),
        SandboxLifecycleMock::destroy_sandbox
            .next_call(matching!(_))
            .returns(Ok(())),
        SandboxLifecycleMock::destroy_sandbox
            .next_call(matching!(_))
            .returns(Ok(())),
    ))
}

fn sandbox(provider_ref: &str) -> BackendSandbox {
    BackendSandbox {
        provider_ref: ProviderRef::new(provider_ref),
        state: SandboxState::Ready,
    }
}

fn snapshot() -> BackendSnapshot {
    BackendSnapshot {
        provider_ref: ProviderRef::new("prepared-image"),
        state: SnapshotState::Ready,
    }
}

fn snapshot_request() -> BackendCreateSnapshotRequest {
    BackendCreateSnapshotRequest {
        snapshot_id: SnapshotId::new(),
        operation_id: OperationId::new(),
        source_provider_ref: ProviderRef::new("prepared-source"),
        correlation_name: "paced-recovery".to_owned(),
        before: BackendSnapshotInventory::default(),
    }
}
