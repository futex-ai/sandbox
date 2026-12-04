//! File staging and settlement for the scripted HTTPS exec fixture.

use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    runtime_routes::{Action, finished},
    runtime_state::RuntimeState,
    wire::Reply,
};

const STAGED_CHUNK: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub(super) struct FileStaging {
    pub(super) chunks: BTreeMap<usize, Vec<u8>>,
    verified: Option<Vec<u8>>,
}

#[derive(Default)]
pub(super) struct FileFixture {
    contents: BTreeMap<(String, String, String), Vec<u8>>,
    pub(super) fences: BTreeSet<String>,
    pub(super) download_sizes: Vec<usize>,
}

impl FileFixture {
    pub(super) fn contains(&self, instance: &str, root: &str, path: &str) -> bool {
        self.contents
            .contains_key(&(instance.to_owned(), root.to_owned(), path.to_owned()))
    }
}

pub(super) fn apply(
    state: &mut RuntimeState,
    instance: &str,
    action: Action,
    args: &[String],
    positional: bool,
) -> Reply {
    match action {
        Action::FileUpload => return upload(state, args),
        Action::Download => return download(state, args),
        _ => {}
    }
    let attempt = &args[4];
    let reply = |code, output: &str| receipt(attempt, &args[6], code, output);
    let staged = state.attempts.get_mut(attempt).unwrap();
    assert_eq!(staged.digest.as_deref(), Some(args[5].as_str()));
    let manifest = staged.manifest.as_ref().unwrap();
    let path = (
        instance.to_owned(),
        manifest["root"].as_str().unwrap().to_owned(),
        manifest["path"].as_str().unwrap().to_owned(),
    );
    match action {
        Action::Read => {
            let Some(bytes) = state.files.contents.get(&path) else {
                return reply(44, "");
            };
            let start = manifest["offset"].as_u64().unwrap().min(bytes.len() as u64) as usize;
            let end = bytes
                .len()
                .min(start + manifest["max_bytes"].as_u64().unwrap() as usize);
            let range = &bytes[start..end];
            let mut sizes = Vec::new();
            for (index, chunk) in range.chunks(STAGED_CHUNK).enumerate() {
                sizes.push(chunk.len());
                staged.files.chunks.insert(index, chunk.to_vec());
            }
            let output = if positional {
                json!([1, attempt, bytes.len(), sizes, digest(range)])
            } else {
                json!({
                    "version": 1, "attempt": attempt, "total_size": bytes.len(),
                    "sizes": sizes, "digest": digest(range),
                })
            };
            reply(0, &output.to_string())
        }
        Action::Assemble => {
            let chunks = std::mem::take(&mut staged.files.chunks);
            let bytes: Vec<_> = chunks.into_values().flatten().collect();
            if !matches_manifest(manifest, &bytes) {
                return reply(51, "");
            }
            staged.files.verified = Some(bytes);
            reply(0, "")
        }
        Action::Write => {
            if state.files.fences.contains(attempt) {
                return reply(50, "");
            }
            let Some(bytes) = staged.files.verified.take() else {
                return reply(49, "");
            };
            assert!(matches_manifest(manifest, &bytes));
            state.files.contents.insert(path, bytes);
            reply(0, "")
        }
        Action::Reconcile => {
            assert_eq!(manifest["retain_fence"], true);
            state.files.fences.insert(attempt.clone());
            staged.files.verified = None;
            let committed = state
                .files
                .contents
                .get(&path)
                .is_some_and(|bytes| matches_manifest(manifest, bytes));
            reply(if committed { 51 } else { 0 }, "")
        }
        Action::Clean => {
            state.attempts.remove(attempt);
            reply(0, "")
        }
        _ => unreachable!(),
    }
}

pub(super) fn positional(state: &mut RuntimeState, instance: &str, args: &[String]) -> Reply {
    apply(state, instance, Action::Read, args, true)
}

fn upload(state: &mut RuntimeState, args: &[String]) -> Reply {
    let attempt = args[0].rsplit('/').next().unwrap();
    let staged = state.attempts.get_mut(attempt).unwrap();
    let offset = number(&args[1]);
    let total = number(&args[2]);
    let index = number(&args[5]);
    let data = STANDARD.decode(&args[4]).unwrap();
    assert!(total <= STAGED_CHUNK && offset + data.len() <= total);
    let bytes = staged.files.chunks.entry(index).or_default();
    assert_eq!(offset, bytes.len());
    bytes.extend(data);
    if bytes.len() == total {
        assert_eq!(digest(bytes), args[3]);
    }
    finished(0, "")
}

fn download(state: &mut RuntimeState, args: &[String]) -> Reply {
    let staged = state.attempts.get(&args[3]).unwrap();
    let bytes = &staged.files.chunks[&number(&args[4])];
    let offset = number(&args[6]);
    let length = number(&args[7]);
    state.files.download_sizes.push(length);
    assert_eq!(number(&args[5]), bytes.len());
    download_reply(offset, &bytes[offset..offset + length], false)
}

pub(super) fn receipt(attempt: &str, action: &str, code: i32, output: &str) -> Reply {
    let value = json!({ "attempt": attempt, "action": action, "code": code, "output": output });
    finished(0, &value.to_string())
}

pub(crate) fn download_reply(offset: usize, bytes: &[u8], truncated: bool) -> Reply {
    let stdout = json!({"offset": offset, "data": STANDARD.encode(bytes), "status": "ended"});
    Reply::json(
        200,
        json!({"exit_code": 0, "stdout": stdout.to_string(), "stderr": "", "truncated": truncated}),
    )
}

fn number(text: &str) -> usize {
    text.parse().unwrap()
}

fn matches_manifest(manifest: &Value, bytes: &[u8]) -> bool {
    manifest["expected_size"] == bytes.len() && manifest["expected_digest"] == digest(bytes)
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
