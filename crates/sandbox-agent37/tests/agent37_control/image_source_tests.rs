//! Image preparation input and running-source refusals before runtime access.

use std::time::Duration;

use sandbox_interface::{
    Error, FILE_TRANSFER_MAX_BYTES, FILE_TRANSFER_PATH_MAX_BYTES, PROCESS_RUN_MAX_ARGV_BYTES,
    ResourceOwner, SandboxImagePreparation, SandboxLifetime, SandboxState,
};

use super::{
    image_tests::{SOURCE, create_source, image_request, input, ready_source},
    support::{CREATED, Fixture, INSTANCE_ID, INSTANCES, assertions::assert_requests},
};

#[tokio::test]
async fn image_preparation_requires_a_platform_owner_before_access() {
    let fixture = Fixture::start().await;
    let mut request = image_request();
    request.owner = ResourceOwner::agent(request.owner.workspace_id, request.sandbox_id.as_uuid());
    let result = fixture.backend.prepare_image(request).await;
    assert!(
        matches!(result, Err(Error::PlatformOwnerRequired)),
        "{result:?}"
    );
    assert_requests(&fixture, &[]);
}

#[tokio::test]
async fn image_preparation_refuses_an_invalid_last_file_before_any_request() {
    let fixture = Fixture::start().await;
    let mut invalid = input("second", b"contents");
    invalid.root = "/tmp/../elsewhere".to_owned();
    let mut request = image_request();
    request.input_files = vec![input("first", b"keep"), invalid];
    let result = fixture.backend.prepare_image(request.clone()).await;
    assert!(
        matches!(result, Err(Error::InvalidFilePath { field: "root" })),
        "{result:?}"
    );

    request.input_files[1].root = "/tmp".to_owned();
    request.input_files[1].path = "../escape".to_owned();
    let result = fixture.backend.prepare_image(request.clone()).await;
    assert!(
        matches!(result, Err(Error::InvalidFilePath { field: "path" })),
        "{result:?}"
    );

    request.input_files[1].path = "é".repeat(FILE_TRANSFER_PATH_MAX_BYTES / 2 + 1);
    let result = fixture.backend.prepare_image(request.clone()).await;
    assert!(
        matches!(
            result,
            Err(Error::TextTooLarge {
                field: "path",
                limit: FILE_TRANSFER_PATH_MAX_BYTES
            })
        ),
        "{result:?}"
    );

    request.input_files[1] = input("oversize", b"");
    request.input_files[1].bytes = vec![0; FILE_TRANSFER_MAX_BYTES + 1];
    let result = fixture.backend.prepare_image(request).await;
    assert!(
        matches!(
            result,
            Err(Error::FileTooLarge {
                limit: FILE_TRANSFER_MAX_BYTES
            })
        ),
        "{result:?}"
    );
    assert_requests(&fixture, &[]);
}

#[tokio::test]
async fn image_preparation_validates_later_command_size_before_staging() {
    let fixture = Fixture::start().await;
    let mut request = image_request();
    request.input_files = vec![input("file", b"content")];
    request
        .verify_commands
        .push("x".repeat(PROCESS_RUN_MAX_ARGV_BYTES));
    let result = fixture.backend.prepare_image(request).await;
    assert!(
        matches!(result, Err(Error::CommandTooLarge { limit }) if limit < PROCESS_RUN_MAX_ARGV_BYTES),
        "{result:?}"
    );
    assert_requests(&fixture, &[]);
}

#[tokio::test]
async fn image_preparation_refuses_running_and_expired_one_shot_sources_before_exec() {
    let fixture = Fixture::start().await;
    let lifetime = SandboxLifetime::OneShot {
        max_lifetime: Duration::from_secs(60),
    };
    let request = create_source(&fixture, lifetime, "general").await;
    for (time, expected) in [
        (CREATED, SandboxState::Failed),
        (CREATED + 60, SandboxState::Destroying),
    ] {
        fixture.set_time(time);
        let result = fixture.backend.prepare_image(request.clone()).await;
        assert!(
            matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
            "{result:?}"
        );
    }
    assert_requests(
        &fixture,
        &[("POST", INSTANCES), ("GET", SOURCE), ("GET", SOURCE)],
    );
}

#[tokio::test]
async fn image_preparation_refuses_nonrunning_sources_before_exec() {
    let (fixture, request) = ready_source().await;
    let cases = [
        ("sleeping", SandboxState::Paused),
        ("waking", SandboxState::Paused),
        ("stopped", SandboxState::Paused),
        ("failed", SandboxState::Failed),
        ("starting", SandboxState::Creating),
    ];
    for (status, expected) in cases {
        fixture.server.status(INSTANCE_ID, status);
        let result = fixture.backend.prepare_image(request.clone()).await;
        assert!(
            matches!(result, Err(Error::SandboxStateConflict { state }) if state == expected),
            "{status}: {result:?}"
        );
    }
    let calls: Vec<_> = [("POST", INSTANCES)]
        .into_iter()
        .chain([("GET", SOURCE); 5])
        .collect();
    assert_requests(&fixture, &calls);
}
