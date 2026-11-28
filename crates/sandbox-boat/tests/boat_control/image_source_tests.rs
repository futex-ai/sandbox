//! Image preparation rejects invalid input and ineligible sources before runtime access.

use sandbox_interface::{
    Error, FILE_TRANSFER_MAX_BYTES, FILE_TRANSFER_PATH_MAX_BYTES, ResourceOwner, SandboxId,
    SandboxImagePreparation, SandboxState,
};
use serde_json::{Value, json};

use super::{
    access_gate_tests::{put_sandbox, sandbox_path},
    support::{fixture::Fixture, image_fixture},
};

#[tokio::test]
async fn non_platform_owner_is_refused_before_files_or_provider_access() {
    let fixture = Fixture::start().await;
    let mut request = image_fixture::request();
    request.owner = ResourceOwner::agent(request.owner.workspace_id, SandboxId::new().as_uuid());
    request
        .input_files
        .push(image_fixture::input("../invalid", b"data"));
    let error = fixture.backend.prepare_image(request).await.unwrap_err();
    assert!(matches!(error, Error::PlatformOwnerRequired), "{error:?}");
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn an_invalid_last_file_prevents_all_provider_access() {
    let fixture = Fixture::start().await;
    let cases = [
        ("relative-root", "file", "root", false),
        ("/workspace/../etc", "file", "root", false),
        ("/workspace", "../file", "path", false),
        ("/workspace", "/absolute", "path", false),
        ("/workspace", "dir//file", "path", false),
        ("/workspace", "a\0b", "path", false),
    ];
    let long = "é".repeat(FILE_TRANSFER_PATH_MAX_BYTES / 2 + 1);
    let long_root = format!("/{long}");
    for (root, path, field, too_long) in cases.into_iter().chain([
        (long_root.as_str(), "file", "root", true),
        ("/workspace", long.as_str(), "path", true),
    ]) {
        let mut request = image_fixture::request();
        let mut invalid = image_fixture::input(path, b"second");
        root.clone_into(&mut invalid.root);
        request.input_files = vec![image_fixture::input("first", b"first"), invalid];
        let error = fixture.backend.prepare_image(request).await.unwrap_err();
        assert!(
            match error {
                Error::TextTooLarge {
                    field: actual,
                    limit,
                } => {
                    too_long && actual == field && limit == FILE_TRANSFER_PATH_MAX_BYTES
                }
                Error::InvalidFilePath { field: actual } => !too_long && actual == field,
                _ => false,
            },
            "{field}, too long {too_long}: {error:?}"
        );
    }
    let mut request = image_fixture::request();
    let mut oversized = image_fixture::input("oversized", b"");
    oversized.bytes = vec![0; FILE_TRANSFER_MAX_BYTES + 1];
    request.input_files = vec![image_fixture::input("first", b"first"), oversized];
    let error = fixture.backend.prepare_image(request).await.unwrap_err();
    assert!(matches!(
        error,
        Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES
        }
    ));
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn ineligible_sources_refuse_before_deadline_update_or_runtime_access() {
    let fixture = Fixture::start().await;
    for (row, expected) in source_refusals() {
        put_sandbox(&fixture, row.clone());
        let before = fixture.captured().len();
        let mut request = image_fixture::request();
        request
            .input_files
            .push(image_fixture::input("file", b"staged"));
        let error = fixture.backend.prepare_image(request).await.unwrap_err();
        assert!(
            matches!(error, Error::SandboxStateConflict { state } if state == expected),
            "{row}: {error:?}"
        );
        let requests = fixture.captured();
        assert_eq!(requests.len(), before + 1, "{row}");
        assert_eq!(requests[before].method, "GET");
        assert_eq!(requests[before].path, sandbox_path());
    }
}

fn source_refusals() -> Vec<(Value, SandboxState)> {
    let failed = SandboxState::Failed;
    let mut one_shot = image_fixture::source();
    one_shot["labels"] = json!({"sandbox.lifetime":"one_shot","sandbox.ttl":"60"});
    one_shot["snapshots"] = json!(false);
    let mut expired = with_value("state", json!("archived"));
    expired["dataExpiredAt"] = json!("2026-11-27T04:19:02Z");
    vec![
        (one_shot, failed),
        (
            with_value("labels", json!({"sandbox.lifetime":"unknown"})),
            failed,
        ),
        (with_value("labels", json!({})), failed),
        (with_value("snapshots", json!(false)), failed),
        (without_field("snapshots"), failed),
        (with_value("holdsCreatorLogins", json!(true)), failed),
        (with_value("holdsCreatorLogins", Value::Null), failed),
        (without_field("holdsCreatorLogins"), failed),
        (with_value("state", json!("archived")), SandboxState::Paused),
        (
            with_value("stop", json!({"status":"pending"})),
            SandboxState::Destroying,
        ),
        (
            with_value("dataExpiredAt", json!("2026-11-27T04:19:02Z")),
            failed,
        ),
        (expired, SandboxState::Destroyed),
    ]
}

fn with_value(field: &str, value: Value) -> Value {
    let mut row = image_fixture::source();
    row[field] = value;
    row
}

fn without_field(field: &str) -> Value {
    let mut row = image_fixture::source();
    row.as_object_mut().unwrap().remove(field);
    row
}
