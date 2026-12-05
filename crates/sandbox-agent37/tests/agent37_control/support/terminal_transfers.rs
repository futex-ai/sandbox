//! Fake input staging and digest-bound transcript exports.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::TerminalState;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    runtime_files::FileStaging,
    runtime_routes::{digest, finished},
    runtime_state::RuntimeState,
    terminal_routes::{STORAGE, Terminals, key, manifest_key},
    wire::Reply,
};

const PROBE_INPUT: &[u8] = b"printf '%s%s\\n' 'terminal-' 'conformance-ready'\n";

#[derive(Default)]
pub(super) struct TerminalStaging {
    key: Option<[u8; 32]>,
    input: Vec<u8>,
    published: bool,
}

pub(super) fn create_key(state: &mut RuntimeState, args: &[String]) -> Reply {
    assert_eq!(args.len(), 2);
    let staging = attempt_staging(state, &args[1], "terminal_input");
    let key: [u8; 32] = Sha256::digest(args[1].as_bytes()).into();
    assert!(staging.key.replace(key).is_none());
    finished(0, &STANDARD.encode(key))
}

pub(super) fn stage_input(state: &mut RuntimeState, args: &[String]) -> Reply {
    assert_eq!(args.len(), 5);
    let staging = attempt_staging(state, &args[0], "terminal_input");
    assert!(!staging.published);
    let offset = args[1].parse::<usize>().unwrap();
    let total = args[2].parse::<usize>().unwrap();
    let masked = STANDARD.decode(&args[4]).unwrap();
    let key = staging.key.as_ref().unwrap();
    let end = offset + masked.len();
    let pad = (offset / 32..end.div_ceil(32)).flat_map(|block| {
        let hash: [u8; 32] = Sha256::new()
            .chain_update(key)
            .chain_update(b"sandbox-terminal-input")
            .chain_update((block as u64).to_be_bytes())
            .finalize()
            .into();
        hash
    });
    let bytes: Vec<_> = masked
        .into_iter()
        .zip(pad.skip(offset % 32))
        .map(|(byte, mask)| byte ^ mask)
        .collect();
    assert!(total <= 4 * 1024 * 1024);
    assert!(bytes.len() <= 64 * 1024);
    assert_eq!(staging.input.len(), offset);
    staging.input.extend_from_slice(&bytes);
    assert!(staging.input.len() <= total);
    if staging.input.len() == total {
        let checksum = digest(&[key.as_slice(), staging.input.as_slice()].concat());
        assert_eq!(checksum, args[3]);
        staging.published = true;
    }
    state.terminals.input_chunks.push((offset, bytes.len()));
    finished(0, "")
}

pub(super) fn deliver(
    terminals: &mut Terminals,
    instance: &str,
    manifest: &Value,
    staged: &mut TerminalStaging,
    expected: &str,
) -> Reply {
    assert_eq!(manifest["expected_size"], 0);
    assert_eq!(manifest["expected_digest"], digest(b""));
    let Some(key) = staged.key.as_ref() else {
        return finished(51, "");
    };
    if !staged.published || digest(&[key.as_slice(), staged.input.as_slice()].concat()) != expected
    {
        return finished(51, "");
    }
    staged.key = None;
    staged.published = false;
    let bytes = std::mem::take(&mut staged.input);
    let Some(terminal) = terminals.records.get_mut(&manifest_key(instance, manifest)) else {
        return finished(44, "");
    };
    assert!(manifest.get("expected").is_some());
    if !terminal.matches(manifest)
        || terminal.reported_state(&terminals.boot) != TerminalState::Ready
    {
        return finished(49, "");
    }
    terminal.append(&bytes);
    if bytes == PROBE_INPUT {
        terminal.append(b"terminal-conformance-ready\r\n");
    }
    terminals.inputs.push(bytes);
    finished(0, "{}\n")
}

pub(super) fn export(
    terminals: &Terminals,
    instance: &str,
    attempt: &str,
    manifest: &Value,
    staged: &mut FileStaging,
) -> Reply {
    assert_eq!(manifest["root"], STORAGE);
    let id = manifest["path"]
        .as_str()
        .unwrap()
        .strip_suffix(".log")
        .unwrap();
    let Some(transcript) = terminals
        .records
        .get(&key(instance, id))
        .and_then(|terminal| terminal.transcript.as_ref())
    else {
        return finished(44, "");
    };
    let start = manifest["offset"]
        .as_u64()
        .unwrap()
        .min(transcript.len() as u64) as usize;
    let maximum = manifest["max_bytes"].as_u64().unwrap() as usize;
    assert!(maximum <= 256 * 1024);
    let end = (start + maximum).min(transcript.len());
    let selected = &transcript[start..end];
    let sizes = if selected.is_empty() {
        Vec::new()
    } else {
        assert!(staged.chunks.insert(0, selected.to_vec()).is_none());
        vec![selected.len()]
    };
    let checksum = digest(selected);
    let header = if terminals.positional_export {
        json!([1, attempt, transcript.len(), sizes, checksum])
    } else {
        json!({
            "version": 1, "attempt": attempt, "total_size": transcript.len(), "sizes": sizes,
            "digest": checksum,
        })
    };
    finished(0, &header.to_string())
}

fn attempt_staging<'a>(
    state: &'a mut RuntimeState,
    directory: &str,
    operation: &str,
) -> &'a mut TerminalStaging {
    let attempt = directory
        .strip_prefix("/home/node/.sandbox-runtime/")
        .unwrap();
    let staged = state.attempts.get_mut(attempt).unwrap();
    assert_eq!(staged.manifest.as_ref().unwrap()["operation"], operation);
    &mut staged.terminal
}
