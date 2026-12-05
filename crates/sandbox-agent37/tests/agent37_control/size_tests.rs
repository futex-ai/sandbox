//! Provider shapes and minimum resource selection through create and recovery.

use sandbox_interface::{
    Error, ResourceAmount, ResourceUnit, SandboxLifecycle, SandboxLifetime, SandboxResources,
    SandboxSizeSelection,
};
use serde_json::json;

use super::{
    create_tests::unsent,
    support::{Fixture, INSTANCES, assertions::assert_requests, create_request},
};

#[tokio::test]
async fn resource_selection_rounds_decimal_gb_and_never_cuts_cpu() {
    let fixture = Fixture::start().await;
    for (profile, selection, expected) in [
        (
            "general",
            SandboxSizeSelection::ProviderSize("4x16".to_owned()),
            json!({"cpu": 4, "memory": 16, "disk": 4}),
        ),
        (
            "general",
            minimum(2, 4, ResourceUnit::Gibibytes, 19, ResourceUnit::Gibibytes),
            json!({"cpu": 4, "memory": 16, "disk": 21}),
        ),
        (
            "virtual-machine",
            minimum(6, 32, ResourceUnit::Gigabytes, 61, ResourceUnit::Gigabytes),
            json!({"cpu": 8, "memory": 64, "disk": 61}),
        ),
    ] {
        let mut request = create_request(SandboxLifetime::IdleAutoPause);
        request.profile = profile.to_owned();
        request.size = Some(selection);
        fixture.backend.create_sandbox(request).await.unwrap();
        let calls = fixture.server.requests();
        assert_eq!(calls.last().unwrap().body["resources"], expected);
    }

    for (profile, selection) in [
        (
            "general",
            minimum(5, 32, ResourceUnit::Gigabytes, 4, ResourceUnit::Gigabytes),
        ),
        (
            "virtual-machine",
            SandboxSizeSelection::ProviderSize("2x4".to_owned()),
        ),
        (
            "general",
            minimum(
                2,
                4,
                ResourceUnit::Gigabytes,
                u64::MAX,
                ResourceUnit::Gibibytes,
            ),
        ),
    ] {
        let mut request = create_request(SandboxLifetime::IdleAutoPause);
        request.profile = profile.to_owned();
        request.size = Some(selection.clone());
        let error = fixture.backend.create_sandbox(request).await.unwrap_err();
        assert!(
            matches!(unsent(error), Error::UnsupportedSizeSelection { selection: value } if value == selection)
        );
    }
    assert_eq!(fixture.server.requests().len(), 3);
}

#[tokio::test]
async fn recovery_checks_size_against_the_catalogue_without_using_the_current_profile() {
    use ResourceUnit::Gigabytes;

    let fixture = Fixture::start().await;
    let mut request = create_request(SandboxLifetime::IdleAutoPause);
    for selection in [
        SandboxSizeSelection::ProviderSize("8x64".to_owned()),
        minimum(8, 64, Gigabytes, 100, Gigabytes),
    ] {
        request.size = Some(selection.clone());
        let result = fixture
            .backend
            .recover_sandbox_create(request.clone())
            .await;
        assert!(matches!(result, Ok(None)), "{selection:?}: {result:?}");
    }
    for selection in [
        SandboxSizeSelection::ProviderSize("16x128".to_owned()),
        minimum(9, 64, Gigabytes, 100, Gigabytes),
        minimum(8, 65, Gigabytes, 100, Gigabytes),
        minimum(8, 64, Gigabytes, 101, Gigabytes),
    ] {
        request.size = Some(selection.clone());
        let result = fixture
            .backend
            .recover_sandbox_create(request.clone())
            .await;
        assert!(
            matches!(&result, Err(Error::UnsupportedSizeSelection { selection: value }) if value == &selection),
            "{selection:?}: {result:?}"
        );
    }
    assert_requests(&fixture, &[("GET", INSTANCES); 2]);
}

fn minimum(
    vcpus: u32,
    memory: u64,
    memory_unit: ResourceUnit,
    disk: u64,
    disk_unit: ResourceUnit,
) -> SandboxSizeSelection {
    SandboxSizeSelection::Resources(SandboxResources {
        vcpus,
        memory: ResourceAmount {
            amount: memory,
            unit: memory_unit,
        },
        disk: ResourceAmount {
            amount: disk,
            unit: disk_unit,
        },
    })
}
