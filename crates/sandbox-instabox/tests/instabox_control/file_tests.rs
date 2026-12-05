//! Exact file bytes, local validation, and provider access through verified TLS.

use sandbox_interface::{
    BackendReadFileRequest, BackendWriteFileRequest, Error, FILE_TRANSFER_MAX_BYTES,
    FILE_TRANSFER_PATH_MAX_BYTES, ProviderRef, SandboxFiles, SandboxState, conformance,
};

use super::support::{fixture::Fixture, resumable::observation, settle::cleans, state::MACHINE_ID};

const EXEC: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/exec";
const UPLOAD: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/files?";
const DOWNLOAD: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/files/content?";

pub(super) fn write(bytes: Vec<u8>) -> BackendWriteFileRequest {
    BackendWriteFileRequest {
        sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
        root: "/workspace".to_owned(),
        path: "file".to_owned(),
        bytes,
    }
}

pub(super) fn read(max_bytes: usize, offset: u64) -> BackendReadFileRequest {
    BackendReadFileRequest {
        sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
        root: "/workspace".to_owned(),
        path: "file".to_owned(),
        max_bytes,
        offset,
    }
}

#[tokio::test]
async fn exercise_files_passes_on_the_local_tls_fake() {
    let fixture = Fixture::start().await;
    conformance::exercise_files(&fixture.backend(), ProviderRef::new(MACHINE_ID))
        .await
        .unwrap();
    cleans(&fixture, 2).await;
    fixture.runtime(|state| {
        assert_eq!(state.active_attempts(), 0);
        assert!(state.files.fences.is_empty());
        let (cleaned, work): (Vec<&str>, Vec<&str>) =
            state.actions.iter().partition(|action| **action == "clean");
        assert_eq!(
            work,
            ["bootstrap", "assemble stdin", "write", "bootstrap", "read"]
        );
        assert_eq!(cleaned.len(), 2);
        assert_eq!(state.actions.last(), Some(&"clean"));
    });
}

#[tokio::test]
async fn inline_stdin_fits_the_exact_base64_limit_and_the_next_byte_uses_native_upload() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let largest = 768 * 1024;
    let inline = vec![0xff; largest];
    backend.write_file(write(inline)).await.unwrap();
    let captured = fixture.captured();
    assert!(captured.iter().all(|row| row.method != "PUT"));
    let assembly = captured
        .iter()
        .find(|row| {
            row.path == EXEC
                && row.body["cmd"]
                    .as_str()
                    .unwrap()
                    .ends_with(" assemble stdin")
        })
        .unwrap();
    assert_eq!(assembly.body["stdin"].as_str().unwrap().len(), 1_048_576);
    assert_eq!(assembly.body["noHistory"], true);
    assert!(!assembly.body["cmd"].as_str().unwrap().contains(" && "));

    let first_call_count = captured.len();
    let staged = vec![0xfe; largest + 1];
    backend.write_file(write(staged.clone())).await.unwrap();
    let captured = fixture.captured();
    let second = &captured[first_call_count..];
    let uploads = captured
        .iter()
        .filter(|row| row.method == "PUT")
        .collect::<Vec<_>>();
    assert_eq!(uploads.len(), 1);
    assert!(uploads[0].path.starts_with(UPLOAD));
    assert_eq!(uploads[0].raw_body, staged);
    assert!(second.iter().any(|row| {
        row.path == EXEC
            && row.body["cmd"].as_str().unwrap().ends_with(" assemble")
            && row.body.get("stdin").is_none()
    }));
    cleans(&fixture, 2).await;
    assert_eq!(fixture.runtime(|state| state.active_attempts()), 0);
}

#[tokio::test]
async fn multi_chunk_transfers_preserve_binary_ranges_and_keep_caller_paths_off_native_routes() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let bytes = (0..5 * 1024 * 1024 + 17)
        .map(|index| (index % 256) as u8)
        .collect::<Vec<_>>();
    let mut write = write(bytes.clone());
    write.path = "nested/caller file.bin".to_owned();
    backend.write_file(write).await.unwrap();
    let max_bytes = 4 * 1024 * 1024 + 3;
    let mut read = read(max_bytes, 7);
    read.path = "nested/caller file.bin".to_owned();
    let selected = backend.read_file(read).await.unwrap();
    assert_eq!(selected.total_size, bytes.len() as u64);
    assert_eq!(selected.bytes, bytes[7..7 + max_bytes]);
    let captured = fixture.captured();
    let native = captured
        .iter()
        .filter(|row| row.path.starts_with(UPLOAD) || row.path.starts_with(DOWNLOAD))
        .collect::<Vec<_>>();
    assert_eq!(native.iter().filter(|row| row.method == "PUT").count(), 2);
    assert_eq!(native.iter().filter(|row| row.method == "GET").count(), 2);
    assert!(native.iter().all(|row| {
        row.path.contains(".sandbox-instabox")
            && row.path.contains("chunk-")
            && !row.path.contains("caller")
            && !row.headers.contains_key("range")
    }));
    assert!(captured.iter().filter(|row| row.path == EXEC).all(|row| {
        !row.body["cmd"]
            .as_str()
            .unwrap()
            .contains("caller file.bin")
    }));
    cleans(&fixture, 2).await;
    assert_eq!(fixture.runtime(|state| state.active_attempts()), 0);
}

#[tokio::test]
async fn empty_files_and_empty_ranges_keep_the_original_file_size() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    backend.write_file(write(Vec::new())).await.unwrap();
    let empty = backend.read_file(read(10, 0)).await.unwrap();
    assert_eq!(empty.total_size, 0);
    assert!(empty.bytes.is_empty());
    backend
        .write_file(write(b"contents".to_vec()))
        .await
        .unwrap();
    for request in [read(0, 0), read(12, u64::MAX)] {
        let export = backend.read_file(request).await.unwrap();
        assert_eq!(export.total_size, 8);
        assert!(export.bytes.is_empty());
    }
    assert!(
        fixture
            .captured()
            .iter()
            .all(|row| !row.path.contains("/files"))
    );
    cleans(&fixture, 5).await;
    assert_eq!(fixture.runtime(|state| state.active_attempts()), 0);
}

#[tokio::test]
async fn invalid_file_paths_and_sizes_fail_before_provider_access() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    for root in [
        "",
        ".",
        "..",
        " /workspace",
        "/workspace/.",
        "/workspace/..",
        "/workspace//tmp",
        "/work\0space",
    ] {
        let mut request = read(1, 0);
        request.root = root.to_owned();
        assert!(
            matches!(
                backend.read_file(request).await,
                Err(Error::InvalidFilePath { field: "root" })
            ),
            "{root:?}"
        );
    }
    for path in ["", ".", "..", "nested/../file", "/file", "a//b", "fi\0le"] {
        let mut request = write(Vec::new());
        request.path = path.to_owned();
        assert!(
            matches!(
                backend.write_file(request).await,
                Err(Error::InvalidFilePath { field: "path" })
            ),
            "{path:?}"
        );
    }
    let mut oversized_root = read(1, 0);
    oversized_root.root = format!("/{}", "a".repeat(FILE_TRANSFER_PATH_MAX_BYTES));
    assert!(matches!(
        backend.read_file(oversized_root).await,
        Err(Error::TextTooLarge {
            field: "root",
            limit: FILE_TRANSFER_PATH_MAX_BYTES
        })
    ));
    let mut oversized_path = write(Vec::new());
    oversized_path.path = "p".repeat(FILE_TRANSFER_PATH_MAX_BYTES + 1);
    assert!(matches!(
        backend.write_file(oversized_path).await,
        Err(Error::TextTooLarge {
            field: "path",
            limit: FILE_TRANSFER_PATH_MAX_BYTES
        })
    ));
    assert!(matches!(
        backend
            .read_file(read(FILE_TRANSFER_MAX_BYTES + 1, 0))
            .await,
        Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES
        })
    ));
    assert!(matches!(
        backend
            .write_file(write(vec![0; FILE_TRANSFER_MAX_BYTES + 1]))
            .await,
        Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES
        })
    ));
    assert!(fixture.captured().is_empty());
}

#[tokio::test]
async fn file_write_preserves_a_leading_space_in_the_file_name() {
    let fixture = Fixture::start().await;
    let mut request = write(b"notes".to_vec());
    request.path = " notes.txt".to_owned();
    fixture.backend().write_file(request).await.unwrap();
    fixture.runtime(|state| assert_eq!(state.manifests[0]["path"], " notes.txt"));
}

#[tokio::test]
async fn manual_suspend_refuses_both_file_calls_before_exec_or_native_transfer() {
    let fixture = Fixture::start().await;
    fixture.put_machine(observation("suspended", "idle_auto_pause"));
    let backend = fixture.backend();
    assert!(matches!(
        backend.write_file(write(b"blocked".to_vec())).await,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Paused
        })
    ));
    assert!(matches!(
        backend.read_file(read(1, 0)).await,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Paused
        })
    ));
    let captured = fixture.captured();
    assert_eq!(
        captured
            .iter()
            .map(|row| (row.method.as_str(), row.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("GET", "/v1/machines/m_abcdefghijklmnopqrstuvwxyz"),
            (
                "GET",
                "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/logs?tail=1"
            ),
            ("GET", "/v1/machines/m_abcdefghijklmnopqrstuvwxyz"),
            (
                "GET",
                "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/logs?tail=1"
            ),
        ]
    );
}
