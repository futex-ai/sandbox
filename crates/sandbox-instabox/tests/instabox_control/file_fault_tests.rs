//! File acknowledgment and reconciliation faults across the real HTTPS client.

use sandbox_interface::{Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, SandboxFiles};
use sandbox_runtime_assets::trusted_runtime::exit_codes;

use super::{
    file_tests::{read, write},
    support::{
        file_state::{DownloadFault, ExportFault, UploadFault},
        fixture::Fixture,
        settle::cleans,
        state::MACHINE_ID,
    },
};

#[tokio::test]
async fn boundary_refusal_returns_internal_and_abandons_file_attempts() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| state.boundary_exit = 60);
    let backend = fixture.backend();
    let read_result = backend.read_file(read(1, 0)).await;
    let write_result = backend.write_file(write(b"payload".to_vec())).await;
    assert!(
        matches!(read_result, Err(Error::Internal(_))),
        "{read_result:?}"
    );
    assert!(
        matches!(write_result, Err(Error::Internal(_))),
        "{write_result:?}"
    );
    fixture.runtime(|state| {
        assert_eq!(
            state.actions,
            ["bootstrap", "abandon", "bootstrap", "abandon"]
        );
        assert_eq!(state.active_attempts(), 0);
    });
}

async fn upload_failure(fault: UploadFault) {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| state.files.upload_fault = Some(fault));
    let result = fixture
        .backend()
        .write_file(write(vec![0; 768 * 1024 + 1]))
        .await;
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    cleans(&fixture, 1).await;
    fixture.runtime(|state| {
        assert_eq!(state.actions, ["bootstrap", "reconcile-resolved", "clean"]);
        assert_eq!(state.active_attempts(), 0);
        assert!(state.files.contents.is_empty());
        assert!(state.files.fences.is_empty());
    });
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|row| row.method == "PUT")
            .count(),
        1
    );
}

#[tokio::test]
async fn wrong_upload_path_size_digest_or_created_runs_resolved_cleanup_before_any_write() {
    for fault in [
        UploadFault::Path,
        UploadFault::Size,
        UploadFault::Digest,
        UploadFault::Created,
    ] {
        upload_failure(fault).await;
    }
}

#[tokio::test]
async fn a_refused_upload_runs_resolved_cleanup_and_returns_retryable_unavailability() {
    upload_failure(UploadFault::Refused).await;
}

#[tokio::test]
async fn assembly_failure_cleans_the_attempt_before_any_atomic_write() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| state.files.assemble_exit = Some(exit_codes::STAGED_PAYLOAD_INVALID));
    let result = fixture
        .backend()
        .write_file(write(b"contents".to_vec()))
        .await;
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    cleans(&fixture, 1).await;
    fixture.runtime(|state| {
        assert_eq!(
            state.actions,
            ["bootstrap", "assemble stdin", "reconcile-resolved", "clean"]
        );
        assert_eq!(state.active_attempts(), 0);
        assert!(state.files.contents.is_empty());
        assert!(state.files.fences.is_empty());
    });
}

async fn download_failure(fault: DownloadFault) {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| {
        state.files.contents.insert(
            (
                MACHINE_ID.to_owned(),
                "/workspace".to_owned(),
                "file".to_owned(),
            ),
            b"payload".to_vec(),
        );
        state.files.download_fault = Some(fault);
    });
    assert!(matches!(
        fixture.backend().read_file(read(7, 0)).await,
        Err(Error::BackendUnavailable { .. })
    ));
    cleans(&fixture, 1).await;
    fixture.runtime(|state| {
        assert_eq!(state.actions, ["bootstrap", "read", "clean"]);
        assert_eq!(state.active_attempts(), 0);
    });
}

#[tokio::test]
async fn a_bad_download_path_http_status_length_or_body_fails_and_cleans_the_export() {
    for fault in [
        DownloadFault::Path,
        DownloadFault::PartialStatus,
        DownloadFault::ContentLength,
        DownloadFault::MissingContentLength,
        DownloadFault::ShortBody,
    ] {
        download_failure(fault).await;
    }
}

#[tokio::test]
async fn a_same_size_download_with_a_different_digest_fails_and_cleans_the_export() {
    download_failure(DownloadFault::SameSizeTamper).await;
}

#[tokio::test]
async fn invalid_export_identity_or_chunk_size_fails_before_any_native_download() {
    for fault in [ExportFault::Attempt, ExportFault::ChunkSize] {
        let fixture = Fixture::start().await;
        fixture.runtime(|state| {
            state.files.contents.insert(
                (
                    MACHINE_ID.to_owned(),
                    "/workspace".to_owned(),
                    "file".to_owned(),
                ),
                b"payload".to_vec(),
            );
            state.files.export_fault = Some(fault);
        });
        assert!(matches!(
            fixture.backend().read_file(read(7, 0)).await,
            Err(Error::BackendUnavailable { .. })
        ));
        assert!(
            fixture
                .captured()
                .iter()
                .all(|row| !row.path.contains("/files/content"))
        );
        cleans(&fixture, 1).await;
        assert_eq!(
            fixture.runtime(|state| state.actions.clone()),
            ["bootstrap", "read", "clean"]
        );
        assert_eq!(fixture.runtime(|state| state.active_attempts()), 0);
    }
}

#[tokio::test]
async fn helper_read_exit_codes_keep_typed_errors_and_clean_the_attempt() {
    for code in [
        exit_codes::NOT_FOUND,
        exit_codes::INVALID_ROOT,
        exit_codes::NOT_REGULAR,
        exit_codes::TOO_LARGE,
        exit_codes::INVALID_PATH,
    ] {
        let fixture = Fixture::start().await;
        fixture.runtime(|state| state.files.read_exit = Some(code));
        let error = fixture.backend().read_file(read(7, 0)).await.err().unwrap();
        assert!(
            matches!(
                (code, error),
                (
                    exit_codes::NOT_FOUND,
                    Error::NotFound {
                        resource: ResourceKind::File
                    }
                ) | (
                    exit_codes::INVALID_ROOT,
                    Error::InvalidFilePath { field: "root" }
                ) | (
                    exit_codes::INVALID_PATH,
                    Error::InvalidFilePath { field: "path" }
                ) | (exit_codes::NOT_REGULAR, Error::FileNotRegular)
                    | (
                        exit_codes::TOO_LARGE,
                        Error::FileTooLarge {
                            limit: FILE_TRANSFER_MAX_BYTES
                        }
                    )
            ),
            "exit code {code}"
        );
        cleans(&fixture, 1).await;
        assert_eq!(
            fixture.runtime(|state| state.actions.clone()),
            ["bootstrap", "read", "clean"]
        );
        assert_eq!(fixture.runtime(|state| state.active_attempts()), 0);
        assert!(
            fixture
                .captured()
                .iter()
                .all(|row| !row.path.contains("/files/content"))
        );
    }
}
