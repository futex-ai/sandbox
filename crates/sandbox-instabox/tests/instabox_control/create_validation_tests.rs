//! Local create and recovery validation preserves typed causes without HTTP.

use std::{sync::Arc, time::Duration};

use sandbox_instabox::{
    InstaboxAdapterError, InstaboxSandboxBackend, control::client::ReqwestInstaboxControlApi,
    transport::http::InstaboxHttpTransportMock,
};
use sandbox_interface::{
    BackendCreateSandboxRequest, Error, ProviderRef, ResourceAmount, ResourceKind, ResourceUnit,
    SandboxConsumer, SandboxLifecycle, SandboxLifetime, SandboxNetworkPolicy, SandboxResources,
    SandboxSizeSelection,
};
use unimock::{MockFn, Unimock, matching};

use super::support::{
    fixture::{self, Fixture},
    requests::create_request,
    state::SNAPSHOT_ID,
};

#[tokio::test]
async fn allowlist_is_rejected_before_create_or_recovery_reads() {
    let fixture = Fixture::empty().await;
    let mut request = create_request();
    request.network = SandboxNetworkPolicy::allowlist(Vec::new()).unwrap();
    assert_unsent_and_unwrapped(&fixture, request, |error| matches!(
        error, Error::UnsupportedNetworkPolicy { policy: SandboxNetworkPolicy::Allowlist { destinations } }
        if destinations.is_empty()
    )).await;
}

#[tokio::test]
async fn invalid_one_shot_lifetime_is_rejected_before_create_or_recovery_reads() {
    let fixture = Fixture::empty().await;
    for max_lifetime in [
        Duration::from_secs(59),
        Duration::from_secs(86_401),
        Duration::from_millis(60_500),
    ] {
        let mut request = create_request();
        request.lifetime = SandboxLifetime::OneShot { max_lifetime };
        assert_unsent_and_unwrapped(&fixture, request, |error| {
            matches!(
                error,
                Error::InvalidSeconds {
                    field: "max_lifetime",
                    minimum: 60,
                    maximum: 86_400
                }
            )
        })
        .await;
    }
}

#[tokio::test]
async fn unknown_profile_is_rejected_before_create_or_recovery_reads() {
    let fixture = Fixture::empty().await;
    let mut request = create_request();
    request.profile = "unknown".to_owned();
    assert_unsent_and_unwrapped(&fixture, request, |error| {
        matches!(error, Error::UnknownProfile)
    })
    .await;
}

#[tokio::test]
async fn unsupported_size_selections_are_rejected_before_create_or_recovery_reads() {
    let fixture = Fixture::empty().await;
    for selection in [
        SandboxSizeSelection::ProviderSize("04vcpu-8192mib".to_owned()),
        SandboxSizeSelection::Resources(SandboxResources {
            vcpus: 4,
            memory: ResourceAmount {
                amount: 8192,
                unit: ResourceUnit::Mebibytes,
            },
            disk: ResourceAmount {
                amount: 20,
                unit: ResourceUnit::Gibibytes,
            },
        }),
    ] {
        let mut request = create_request();
        request.size = Some(selection.clone());
        assert_unsent_and_unwrapped(&fixture, request, |error| {
            matches!(
                error, Error::UnsupportedSizeSelection { selection: actual } if actual == &selection
            )
        })
        .await;
    }
}

#[tokio::test]
async fn invalid_deployment_identity_is_rejected_before_create_or_recovery_reads() {
    let fixture = Fixture::empty().await;
    for id in ["", " padded", &"d".repeat(257)] {
        let mut request = create_request();
        request.deployment_id = id.to_owned();
        assert_unsent_and_unwrapped(&fixture, request, |error| {
            matches!(
                adapter_error(error),
                Some(InstaboxAdapterError::InvalidDeploymentId)
            )
        })
        .await;
    }
}

#[tokio::test]
async fn invalid_snapshot_identity_is_rejected_before_create_or_recovery_reads() {
    let fixture = Fixture::empty().await;
    let mut request = create_request();
    request.snapshot_provider_ref = Some(ProviderRef::new("../invalid"));
    assert_unsent_and_unwrapped(&fixture, request, |error| {
        matches!(
            adapter_error(error),
            Some(InstaboxAdapterError::InvalidSnapshotId)
        )
    })
    .await;
}

#[tokio::test]
async fn browser_snapshot_source_is_rejected_before_create_or_recovery_reads() {
    let fixture = Fixture::empty().await;
    let mut request = create_request();
    request.consumer = SandboxConsumer::Browser;
    request.snapshot_provider_ref = Some(ProviderRef::new(SNAPSHOT_ID));
    assert_unsent_and_unwrapped(&fixture, request, |error| {
        matches!(
            error,
            Error::RuntimeConsumerRequired {
                resource: ResourceKind::Snapshot,
                consumer: SandboxConsumer::Browser
            }
        )
    })
    .await;
}

#[tokio::test]
async fn transport_invalid_request_keeps_unsent_cause() {
    let transport = Unimock::new(
        InstaboxHttpTransportMock::send
            .some_call(matching!(_))
            .returns(Err(InstaboxAdapterError::InvalidRequest)),
    );
    let control = ReqwestInstaboxControlApi::with_transport(Arc::new(transport));
    let backend =
        InstaboxSandboxBackend::with_clients(fixture::config("fixture-key"), Arc::new(control));
    let result = backend.create_sandbox(create_request()).await;
    assert!(
        matches!(result, Err(Error::SandboxCreateNotSent { ref source })
        if matches!(adapter_error(source), Some(InstaboxAdapterError::InvalidRequest))),
        "{result:?}"
    );
}

fn adapter_error(error: &Error) -> Option<&InstaboxAdapterError> {
    let Error::Internal(error) = error else {
        return None;
    };
    error.source_ref().downcast_ref()
}

async fn assert_unsent_and_unwrapped(
    fixture: &Fixture,
    request: BackendCreateSandboxRequest,
    is_expected: impl Fn(&Error) -> bool,
) {
    let backend = fixture.backend();
    let result = backend.create_sandbox(request.clone()).await;
    assert!(
        matches!(result, Err(Error::SandboxCreateNotSent { ref source }) if is_expected(source)),
        "{result:?}"
    );
    let result = backend.recover_sandbox_create(request).await;
    assert!(
        matches!(result, Err(ref error) if is_expected(error)),
        "{result:?}"
    );
    assert_eq!(fixture.captured().len(), 0);
}
