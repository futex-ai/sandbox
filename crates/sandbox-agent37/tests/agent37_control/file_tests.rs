//! File range, validation, and lifetime probes over the production exec client.

use std::time::Duration;

use sandbox_interface::{
    BackendReadFileRequest, BackendWriteFileRequest, Error, FILE_TRANSFER_MAX_BYTES,
    FILE_TRANSFER_PATH_MAX_BYTES, ProviderRef, SandboxFiles, SandboxLifecycle, SandboxLifetime,
    SandboxState, conformance::exercise_files,
};

use super::support::{Action, CREATED, Fault, Fixture, config, create_request, download_reply};

pub(super) fn write(reference: &ProviderRef, bytes: Vec<u8>) -> BackendWriteFileRequest {
    BackendWriteFileRequest {
        sandbox_provider_ref: reference.clone(),
        root: "/workspace".to_owned(),
        path: "file".to_owned(),
        bytes,
    }
}

fn read(reference: &ProviderRef, offset: u64, max_bytes: usize) -> BackendReadFileRequest {
    BackendReadFileRequest {
        sandbox_provider_ref: reference.clone(),
        root: "/workspace".to_owned(),
        path: "file".to_owned(),
        offset,
        max_bytes,
    }
}

#[tokio::test]
async fn file_shared_probe_replaces_and_reads_a_regular_file() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    exercise_files(&fixture.backend, reference).await.unwrap();
    assert_eq!(fixture.server.file_state(), (0, 0));
}

#[tokio::test]
async fn file_exec_slices_keep_binary_ranges_and_the_original_size() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let bytes: Vec<_> = (0..4_194_341).map(|index| (index % 251) as u8).collect();
    fixture
        .backend
        .write_file(write(&reference, bytes.clone()))
        .await
        .unwrap();
    let output = fixture
        .backend
        .read_file(read(&reference, 7, 4_194_307))
        .await
        .unwrap();
    assert_eq!(output.total_size, 4_194_341);
    assert!(output.bytes == bytes[7..4_194_314]);
    assert!(
        fixture
            .server
            .file_download_sizes()
            .into_iter()
            .all(|length| length <= 262_144)
    );
    let actions = fixture.server.runtime_actions();
    for (kind, expected) in [(Action::FileUpload, 65), (Action::Download, 17)] {
        assert_eq!(
            actions.iter().filter(|&&action| action == kind).count(),
            expected
        );
    }
    assert_eq!(fixture.server.file_state(), (0, 0));
    let result = fixture
        .backend
        .read_file(read(&reference, u64::MAX, 1))
        .await
        .unwrap();
    assert_eq!(result.total_size, 4_194_341);
    assert!(result.bytes.is_empty());
}

#[tokio::test]
async fn file_same_size_download_corruption_fails_digest_validation() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture
        .backend
        .write_file(write(&reference, b"good".to_vec()))
        .await
        .unwrap();
    fixture.server.runtime_fault(
        Action::Download,
        Fault::Reply(download_reply(0, b"evil", false)),
    );
    assert!(matches!(
        fixture.backend.read_file(read(&reference, 0, 4)).await,
        Err(Error::BackendUnavailable { .. })
    ));
    assert_eq!(fixture.server.file_state(), (0, 0));
}

#[tokio::test]
async fn file_rejects_a_positional_export_header_before_downloading() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture
        .backend
        .write_file(write(&reference, b"data".to_vec()))
        .await
        .unwrap();
    fixture.server.runtime_fault(Action::Read, Fault::FileArray);
    let result = fixture.backend.read_file(read(&reference, 0, 4)).await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { .. })),
        "{result:?}"
    );
    assert!(!fixture.server.runtime_calls().contains(&Action::Download));
    assert_eq!(fixture.server.file_state(), (0, 0));
}

#[tokio::test]
async fn file_truncated_download_fails_with_an_otherwise_valid_reply() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture
        .backend
        .write_file(write(&reference, b"good".to_vec()))
        .await
        .unwrap();
    fixture.server.runtime_fault(
        Action::Download,
        Fault::Reply(download_reply(0, b"good", true)),
    );
    assert!(matches!(
        fixture.backend.read_file(read(&reference, 0, 4)).await,
        Err(Error::BackendUnavailable { .. })
    ));
    assert_eq!(fixture.server.file_state(), (0, 0));
}

#[tokio::test]
async fn file_path_and_size_fail_before_any_provider_request() {
    let fixture = Fixture::start().await;
    let reference = ProviderRef::new("box0000001");
    let mut invalid = read(&reference, 0, 1);
    invalid.root = "/workspace/../etc".to_owned();
    assert!(matches!(
        fixture.backend.read_file(invalid).await,
        Err(Error::InvalidFilePath { field: "root" })
    ));
    let mut invalid = write(&reference, Vec::new());
    invalid.path = "a//b".to_owned();
    assert!(matches!(
        fixture.backend.write_file(invalid).await,
        Err(Error::InvalidFilePath { field: "path" })
    ));
    let mut too_long = write(&reference, Vec::new());
    too_long.path = "é".repeat(2049);
    assert!(matches!(
        fixture.backend.write_file(too_long).await,
        Err(Error::TextTooLarge {
            field: "path",
            limit: FILE_TRANSFER_PATH_MAX_BYTES
        })
    ));
    assert!(matches!(
        fixture
            .backend
            .read_file(read(&reference, 0, FILE_TRANSFER_MAX_BYTES + 1))
            .await,
        Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES
        })
    ));
    assert!(matches!(
        fixture
            .backend
            .write_file(write(&reference, vec![0; FILE_TRANSFER_MAX_BYTES + 1]))
            .await,
        Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES
        })
    ));
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test]
async fn file_expired_one_shot_reads_and_writes_send_no_exec() {
    let fixture = Fixture::with_config(config(), CREATED).await;
    let reference = fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        }))
        .await
        .unwrap()
        .provider_ref;
    fixture.set_time(CREATED + 60);
    assert!(matches!(
        fixture.backend.read_file(read(&reference, 0, 1)).await,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Destroying
        })
    ));
    assert!(matches!(
        fixture
            .backend
            .write_file(write(&reference, Vec::new()))
            .await,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Destroying
        })
    ));
    assert!(fixture.server.runtime_calls().is_empty());
}
