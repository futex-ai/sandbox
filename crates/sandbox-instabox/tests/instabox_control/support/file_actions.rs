//! Trusted file helpers simulated from the exact stdin bundle and staged bytes.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::FILE_TRANSFER_MAX_BYTES;
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes,
    staged::{CHUNK_BYTES, digest},
};
use serde_json::{Value, json};

use super::{
    file_state::ExportFault,
    runtime_routes::{exit, finished},
    runtime_state::RuntimeState,
    state::provider_error,
    wire::{CapturedRequest, Reply},
};

pub(super) fn handle(
    state: &mut RuntimeState,
    request: &CapturedRequest,
    machine: &str,
    words: &[&str],
) -> Option<Reply> {
    match words {
        [.., attempt, _, "read"] => Some(read(state, machine, attempt)),
        [.., attempt, _, "assemble"] => Some(assemble(state, attempt, None)),
        [.., attempt, _, "assemble", "stdin"] => {
            let bytes = STANDARD
                .decode(request.body["stdin"].as_str().unwrap())
                .unwrap();
            Some(assemble(state, attempt, Some(bytes)))
        }
        [.., attempt, _, "write"] => Some(write(state, machine, attempt)),
        [.., attempt, _, "reconcile"] => Some(reconcile(state, machine, attempt, true)),
        [.., attempt, _, "reconcile-resolved"] => Some(reconcile(state, machine, attempt, false)),
        _ => None,
    }
}

fn file_key(machine: &str, manifest: &Value) -> (String, String, String) {
    (
        machine.to_owned(),
        manifest["root"].as_str().unwrap().to_owned(),
        manifest["path"].as_str().unwrap().to_owned(),
    )
}

fn matches_payload(manifest: &Value, bytes: &[u8]) -> bool {
    manifest["expected_size"].as_u64() == Some(bytes.len() as u64)
        && manifest["expected_digest"].as_str() == Some(&digest(bytes))
}

fn read(state: &mut RuntimeState, machine: &str, attempt: &str) -> Reply {
    state.actions.push("read");
    if let Some(code) = state.files.read_exit {
        return finished(code);
    }
    let manifest = &state.attempts[attempt].manifest;
    assert_eq!(manifest["operation"], "read");
    let key = file_key(machine, manifest);
    let offset = manifest["offset"].as_u64().unwrap();
    let maximum = manifest["max_bytes"].as_u64().unwrap() as usize;
    let header = match export(state, attempt, &key, offset, maximum) {
        Ok(header) => header,
        Err(code) => return finished(code),
    };
    let mut result = exit(0);
    result["stdout"] = json!(header);
    Reply::json(200, result)
}

pub(super) fn export(
    state: &mut RuntimeState,
    attempt: &str,
    key: &(String, String, String),
    offset: u64,
    maximum: usize,
) -> Result<String, i32> {
    let Some(data) = state.files.contents.get(key) else {
        return Err(exit_codes::NOT_FOUND);
    };
    if data.len() > FILE_TRANSFER_MAX_BYTES {
        return Err(exit_codes::TOO_LARGE);
    }
    let process = state.attempts.get_mut(attempt).unwrap();
    let start = offset.min(data.len() as u64) as usize;
    let count = maximum.min(data.len() - start);
    let selected = &data[start..start + count];
    let mut sizes = Vec::new();
    for (index, chunk) in selected.chunks(CHUNK_BYTES).enumerate() {
        process.chunks.insert(index, chunk.to_vec());
        sizes.push(chunk.len());
    }
    let mut header = json!({
        "version":1, "attempt":attempt, "total_size":data.len(),
        "sizes":sizes, "digest":digest(selected),
    });
    match state.files.export_fault {
        Some(ExportFault::Attempt) => header["attempt"] = json!("ffffffffffffffffffffffffffffffff"),
        Some(ExportFault::ChunkSize) => header["sizes"][0] = json!(sizes[0] + 1),
        None => (),
    }
    Ok(header.to_string())
}

fn assemble(state: &mut RuntimeState, attempt: &str, inline: Option<Vec<u8>>) -> Reply {
    state.actions.push(if inline.is_some() {
        "assemble stdin"
    } else {
        "assemble"
    });
    if let Some(code) = state.files.assemble_exit {
        return finished(code);
    }
    let process = state.attempts.get_mut(attempt).unwrap();
    assert_eq!(process.manifest["operation"], "write");
    let bytes = match inline {
        Some(bytes) => {
            assert!(process.chunks.is_empty());
            bytes
        }
        None => {
            let chunks = std::mem::take(&mut process.chunks);
            chunks.into_values().flatten().collect()
        }
    };
    if !matches_payload(&process.manifest, &bytes) {
        return finished(exit_codes::STAGED_PAYLOAD_INVALID);
    }
    process.payload = Some(bytes);
    finished(0)
}

fn write(state: &mut RuntimeState, machine: &str, attempt: &str) -> Reply {
    state.actions.push("write");
    if let Some((status, code)) = state.files.write_refusal {
        return provider_error(status, code, true, None, None);
    }
    let process = state.attempts.get_mut(attempt).unwrap();
    let payload = process.payload.take().unwrap();
    assert!(matches_payload(&process.manifest, &payload));
    let code = state.files.write_exit.unwrap_or(0);
    if code == 0 || state.files.write_committed {
        state
            .files
            .contents
            .insert(file_key(machine, &process.manifest), payload);
    }
    finished(code).held(state.files.write_hold.take())
}

fn reconcile(state: &mut RuntimeState, machine: &str, attempt: &str, retain: bool) -> Reply {
    state.actions.push(if retain {
        "reconcile"
    } else {
        "reconcile-resolved"
    });
    if let Some((status, code)) = state.files.cleanup_refusal {
        return provider_error(status, code, true, None, None);
    }
    let process = state.attempts.get_mut(attempt).unwrap();
    process.payload = None;
    let committed = state
        .files
        .contents
        .get(&file_key(machine, &process.manifest))
        .is_some_and(|bytes| matches_payload(&process.manifest, bytes));
    state.files.fences.insert(attempt.to_owned());
    if state.files.cleanup_failure {
        return finished(exit_codes::RECONCILIATION_FAILED);
    }
    if !retain {
        state.files.fences.remove(attempt);
    }
    finished(if committed {
        exit_codes::WRITE_COMMITTED
    } else {
        0
    })
}
