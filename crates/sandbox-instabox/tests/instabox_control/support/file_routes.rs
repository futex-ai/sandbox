//! Raw private-file routes with independently corruptible acknowledgment fields.

use std::collections::BTreeMap;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use sandbox_runtime_assets::trusted_runtime::staged::{CHUNK_BYTES, digest};
use serde_json::json;
use url::Url;

use super::{
    file_state::{DownloadFault, UploadFault},
    state::{State, error, provider_error},
    wire::{Body, CapturedRequest, Reply},
};

fn staging_file(path: &str) -> (&str, &str) {
    let (attempt, name) = path
        .strip_prefix("/data/home/.sandbox-instabox/")
        .unwrap()
        .split_once('/')
        .unwrap();
    assert_eq!(attempt.len(), 32);
    assert!(attempt.bytes().all(|byte| byte.is_ascii_hexdigit()));
    (attempt, name)
}

fn chunk_index(name: &str) -> usize {
    name.strip_prefix("chunk-").unwrap().parse().unwrap()
}

pub(super) fn upload(state: &mut State, request: &CapturedRequest, id: &str, url: &Url) -> Reply {
    if !state.machines.contains_key(id) {
        return error(404, "not_found");
    }
    let query = url.query_pairs().collect::<BTreeMap<_, _>>();
    assert_eq!(query.len(), 2);
    assert_eq!(query["mode"], "0600");
    assert_eq!(request.headers["content-type"], "application/octet-stream");
    let path = query["path"].as_ref();
    let (attempt, name) = staging_file(path);
    let data = &request.raw_body;
    assert!((1..=CHUNK_BYTES).contains(&data.len()));
    let fault = state.runtime.files.upload_fault;
    if matches!(fault, Some(UploadFault::Refused)) {
        return provider_error(429, "quota_exceeded", true, None, None);
    }
    if name == "bundle.json" {
        state.runtime.record_bundle(attempt, data);
    } else if name == "terminal-input" {
        let mut bytes = data.clone();
        if state.runtime.terminals.tamper_staged_input {
            bytes[0] ^= 1;
        }
        let attempt = state.runtime.attempts.get_mut(attempt).unwrap();
        assert!(attempt.terminal_input.replace(bytes).is_none());
    } else {
        let attempt = state.runtime.attempts.get_mut(attempt).unwrap();
        assert!(
            attempt
                .chunks
                .insert(chunk_index(name), data.clone())
                .is_none()
        );
    }
    let mut written = json!({
        "path": path, "size": data.len(), "sha256": digest(data), "mode":"0600", "created": true,
    });
    match fault {
        Some(UploadFault::Path) => written["path"] = json!(format!("{path}-other")),
        Some(UploadFault::Size) => written["size"] = json!(data.len() + 1),
        Some(UploadFault::Digest) => written["sha256"] = json!(digest(b"other")),
        Some(UploadFault::Created) => written["created"] = json!(false),
        _ => (),
    }
    Reply::json(201, written).held(state.runtime.files.upload_hold.take())
}

pub(super) fn download(state: &mut State, request: &CapturedRequest, id: &str, url: &Url) -> Reply {
    if !state.machines.contains_key(id) {
        return error(404, "not_found");
    }
    let query = url.query_pairs().collect::<BTreeMap<_, _>>();
    assert_eq!(query.len(), 1);
    assert!(!request.headers.contains_key("range"));
    let path = query["path"].as_ref();
    let (attempt, name) = staging_file(path);
    let mut bytes = state.runtime.attempts[attempt].chunks[&chunk_index(name)].clone();
    let fault = state.runtime.files.download_fault;
    let resolved = if matches!(fault, Some(DownloadFault::Path)) {
        format!("{path}-other")
    } else {
        path.to_owned()
    };
    let status = if matches!(fault, Some(DownloadFault::PartialStatus)) {
        206
    } else {
        200
    };
    let body = match fault {
        Some(DownloadFault::ContentLength) => Body::Incomplete {
            declared_length: bytes.len() + 1,
            prefix: bytes,
            stalled: None,
        },
        Some(DownloadFault::ShortBody) => {
            let declared_length = bytes.len();
            assert!(bytes.pop().is_some());
            Body::Incomplete {
                declared_length,
                prefix: bytes,
                stalled: None,
            }
        }
        Some(DownloadFault::MissingContentLength) => Body::Chunked(vec![bytes]),
        Some(DownloadFault::SameSizeTamper) => {
            bytes[0] ^= 1;
            Body::Fixed(bytes)
        }
        _ => Body::Fixed(bytes),
    };
    Reply {
        status,
        headers: vec![
            (
                "Content-Type".to_owned(),
                "application/octet-stream".to_owned(),
            ),
            (
                "X-Instabox-File-Path".to_owned(),
                utf8_percent_encode(&resolved, NON_ALPHANUMERIC).to_string(),
            ),
            ("X-Instabox-File-Mode".to_owned(), "0600".to_owned()),
        ],
        body,
    }
    .held(state.runtime.files.download_hold.take())
}
