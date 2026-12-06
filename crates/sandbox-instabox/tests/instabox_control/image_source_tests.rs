//! Refusals before edits or runtime access to the image source.

use sandbox_interface::{
    Error, IMAGE_COMMAND_OUTPUT_MAX_BYTES, PROCESS_RUN_MAX_ARGV_BYTES, RealizeImageFileInput,
    ResourceKind, ResourceOwner, SandboxConsumer, SandboxImagePreparation, SandboxState,
};
use sandbox_runtime_assets::trusted_runtime::image;
use serde_json::json;
use uuid::Uuid;

use super::support::{
    image_fixture,
    resumable::{MACHINE_PATH, call_targets},
    state::MACHINE_ID,
};

#[tokio::test]
async fn image_preparation_refuses_an_agent_before_input_validation_or_provider_access() {
    let fixture = image_fixture::start().await;
    let mut request = image_fixture::request();
    request.owner = ResourceOwner::agent(Uuid::now_v7(), Uuid::now_v7());
    request.input_files = vec![file("../outside")];
    let result = fixture.backend().prepare_image(request).await;
    assert!(
        matches!(result, Err(Error::PlatformOwnerRequired)),
        "{result:?}"
    );
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn image_preparation_validates_the_last_file_before_staging_the_first() {
    let fixture = image_fixture::start().await;
    let mut request = image_fixture::request();
    request.input_files = vec![file("first"), file("../outside")];
    let result = fixture.backend().prepare_image(request).await;
    assert!(
        matches!(result, Err(Error::InvalidFilePath { field: "path" })),
        "{result:?}"
    );
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn image_preparation_rejects_an_oversized_last_verification_before_provider_access() {
    let fixture = image_fixture::start().await;
    let mut request = image_fixture::request();
    request.input_files = vec![file("first")];
    let wrapper = [
        "/usr/bin/python3",
        "-I",
        "-S",
        "-c",
        image::CAPTURE_SOURCE,
        &IMAGE_COMMAND_OUTPUT_MAX_BYTES.to_string(),
        "set -eu\n",
    ];
    let limit = PROCESS_RUN_MAX_ARGV_BYTES - wrapper.iter().map(|arg| arg.len()).sum::<usize>();
    request.verify_commands = vec!["true".to_owned(), "x".repeat(limit + 1)];
    let result = fixture.backend().prepare_image(request).await;
    assert!(
        matches!(result, Err(Error::CommandTooLarge { limit: reported }) if reported == limit),
        "{result:?}"
    );
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn image_preparation_refuses_ineligible_sources_before_runtime_access() {
    for (case, metadata, refused_consumer) in [
        (
            "one-shot",
            json!({"sandbox.lifetime":"one_shot", "sandbox.ttl":"60"}),
            None,
        ),
        (
            "unknown lifetime",
            json!({"sandbox.lifetime":"unknown"}),
            None,
        ),
        (
            "incomplete one-shot",
            json!({"sandbox.lifetime":"one_shot"}),
            None,
        ),
        (
            "browser",
            json!({"sandbox.lifetime":"idle_auto_pause", "sandbox.consumer":"browser"}),
            Some(SandboxConsumer::Browser),
        ),
    ] {
        let fixture = image_fixture::start().await;
        let mut machine = fixture.machine(MACHINE_ID);
        machine["metadata"] = metadata;
        fixture.put_machine(machine);
        let result = fixture
            .backend()
            .prepare_image(image_fixture::request())
            .await;
        let refused = match (refused_consumer, &result) {
            (
                None,
                Err(Error::SandboxStateConflict {
                    state: SandboxState::Failed,
                }),
            ) => true,
            (
                Some(expected),
                Err(Error::RuntimeConsumerRequired {
                    resource: ResourceKind::Snapshot,
                    consumer,
                }),
            ) => *consumer == expected,
            _ => false,
        };
        assert!(refused, "{case}: {result:?}");
        assert_eq!(
            call_targets(&fixture.captured()),
            [("GET", MACHINE_PATH)],
            "{case}"
        );
    }
}

fn file(path: &str) -> RealizeImageFileInput {
    RealizeImageFileInput {
        root: "/workspace".to_owned(),
        path: path.to_owned(),
        bytes: b"input".to_vec(),
    }
}
