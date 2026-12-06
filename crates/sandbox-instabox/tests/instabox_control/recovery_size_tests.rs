//! Recovery uses the original profile size recorded on the machine.

use std::sync::Arc;

use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxSandboxBackend, InstaboxSize,
};
use sandbox_interface::{Error, SandboxLifecycle, SandboxState};
use serde_json::json;

use super::support::{
    fixture::{Fixture, profile},
    requests::{CREATE_NAME_PATH, CREATED_ID, RECOVERY_LIST_PATH, create_request},
    wire::Reply,
};

#[tokio::test]
async fn recovery_uses_the_recorded_size_after_a_profile_edit() {
    let fixture = with_profile_machine().await;
    let original_config = fixture.config("fixture-key");
    let config = InstaboxAdapterConfig::new(
        original_config.backend_id(),
        "fixture-key",
        [(
            "general".to_owned(),
            InstaboxProfile {
                size: InstaboxSize::new(8, 16384).unwrap(),
                ..profile()
            },
        )]
        .into(),
        original_config.runtime_conventions().clone(),
    )
    .unwrap()
    .with_api_origin(original_config.api_origin())
    .unwrap();
    let backend =
        InstaboxSandboxBackend::with_clients(config, Arc::new(fixture.control(Default::default())));
    let result = backend.recover_sandbox_create(create_request()).await;
    assert!(
        matches!(result, Ok(Some(ref sandbox))
            if sandbox.provider_ref.as_str() == CREATED_ID && sandbox.state == SandboxState::Ready),
        "{result:?}"
    );
    assert_eq!(
        fixture.captured()[1..]
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>(),
        [("GET", RECOVERY_LIST_PATH), ("GET", CREATE_NAME_PATH)]
    );
}

#[tokio::test]
async fn recovery_rejects_missing_malformed_or_inconsistent_profile_size_labels() {
    let fixture = with_profile_machine().await;
    let backend = fixture.backend();
    let original = fixture.machine(CREATED_ID);
    for label in [Some("8vcpu-8192mib"), Some("04vcpu-8192mib"), None] {
        let mut conflict = original.clone();
        let metadata = conflict["metadata"].as_object_mut().unwrap();
        match label {
            Some(label) => metadata.insert("sandbox.size".to_owned(), json!(label)),
            None => metadata.remove("sandbox.size"),
        };
        fixture.put_machine(conflict);
        let result = backend.recover_sandbox_create(create_request()).await;
        assert!(
            matches!(result, Err(Error::Internal(_))),
            "{label:?}: {result:?}"
        );
    }
}

#[tokio::test]
async fn recovery_rejects_different_profile_sizes_across_reads_of_one_machine() {
    let fixture = with_profile_machine().await;
    let mut conflict = fixture.machine(CREATED_ID);
    conflict["metadata"]["sandbox.size"] = json!("8vcpu-16384mib");
    conflict["spec"]["vcpus"] = json!(8);
    conflict["spec"]["memMiB"] = json!(16384);
    fixture.reply_once(
        "GET",
        RECOVERY_LIST_PATH,
        Reply::json(200, json!({"machines": [conflict], "nextCursor": null})),
    );
    let result = fixture
        .backend()
        .recover_sandbox_create(create_request())
        .await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

async fn with_profile_machine() -> Fixture {
    let fixture = Fixture::empty().await;
    let created = fixture.backend().create_sandbox(create_request()).await;
    assert!(
        matches!(created, Ok(ref sandbox) if sandbox.provider_ref.as_str() == CREATED_ID),
        "{created:?}"
    );
    fixture
}
