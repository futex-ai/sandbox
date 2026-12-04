//! Private native transfer diagnostics and route validation.

use std::time::Duration;

use crate::{error::Error, transport::runtime_route::StagedFile};

use super::{ChunkDownload, FileWritten, StagedUpload};

const MACHINE: &str = "m_abcdefghijklmnopqrstuvwxyz";
const ATTEMPT: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn file_transport_debug_omits_native_paths_identity_bytes_and_digests() {
    let upload = StagedUpload {
        target: StagedFile::chunk(MACHINE, ATTEMPT, 0).unwrap(),
        bytes: b"private file contents".to_vec(),
        timeout: Duration::from_secs(20),
    };
    let download = ChunkDownload {
        target: StagedFile::chunk(MACHINE, ATTEMPT, 0).unwrap(),
        expected_bytes: upload.bytes.len(),
        timeout: upload.timeout,
    };
    let view = upload.target.view();
    let reply = FileWritten {
        path: view.native_path(),
        size: upload.bytes.len(),
        sha256: "private file digest".to_owned(),
        created: true,
    };
    for debug in [
        format!("{upload:?} {download:?} {reply:?} {view:?}"),
        format!("{upload:#?} {download:#?} {reply:#?} {view:#?}"),
    ] {
        for secret in [
            MACHINE,
            ATTEMPT,
            &reply.path,
            &reply.sha256,
            "private file contents",
            "chunk-0",
        ] {
            assert!(!debug.contains(secret));
        }
        assert!(debug.contains("byte_count"));
        assert!(debug.contains("expected_bytes"));
        assert!(debug.contains("created"));
        assert!(!debug.contains(&format!("{:?}", upload.bytes)));
        assert!(!debug.contains(&format!("{:#?}", upload.bytes)));
    }
}

#[test]
fn a_native_chunk_cannot_name_a_caller_path_or_index_outside_an_attempt() {
    for (machine, attempt, index) in [
        ("/caller/file", ATTEMPT, 0),
        (MACHINE, "/caller/file", 0),
        (MACHINE, ATTEMPT, 64),
    ] {
        assert!(matches!(
            StagedFile::chunk(machine, attempt, index),
            Err(Error::InvalidRequest)
        ));
    }
}
