//! Fake input staging and digest-bound transcript exports.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::TerminalState;
use serde_json::{Value, json};

use super::{
    runtime_routes::{digest, finished},
    runtime_state::RuntimeState,
    terminal_routes::{STORAGE, Terminals, key, manifest_key},
    wire::Reply,
};

const PROBE_INPUT: &[u8] = b"printf '%s%s\\n' 'terminal-' 'conformance-ready'\n";

#[derive(Default)]
pub(super) struct TerminalStaging {
    input: Vec<u8>,
    published: bool,
    export: Option<Vec<u8>>,
}

pub(super) fn stage_input(state: &mut RuntimeState, args: &[String]) -> Reply {
    assert_eq!(args.len(), 5);
    let staging = attempt_staging(state, &args[0], "terminal_input");
    assert!(!staging.published);
    let offset = args[1].parse::<usize>().unwrap();
    let total = args[2].parse::<usize>().unwrap();
    let bytes = STANDARD.decode(&args[4]).unwrap();
    assert!(total <= 4 * 1024 * 1024);
    assert!(bytes.len() <= 64 * 1024);
    assert_eq!(staging.input.len(), offset);
    staging.input.extend_from_slice(&bytes);
    assert!(staging.input.len() <= total);
    if staging.input.len() == total {
        assert_eq!(digest(&staging.input), args[3]);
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
) -> Reply {
    if !std::mem::take(&mut staged.published) {
        return finished(51, "");
    }
    let bytes = std::mem::take(&mut staged.input);
    if bytes.len() as u64 != manifest["expected_size"]
        || digest(&bytes) != manifest["expected_digest"]
    {
        return finished(51, "");
    }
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
    staged: &mut TerminalStaging,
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
        assert!(staged.export.replace(selected.to_vec()).is_none());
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

pub(super) fn download(state: &mut RuntimeState, args: &[String]) -> Reply {
    assert_eq!(args.len(), 4);
    let staging = attempt_staging(state, &args[0], "read");
    assert_eq!(args[1], "chunk-0");
    assert_eq!(args[2], "0");
    let data = staging.export.as_ref().unwrap();
    assert_eq!(args[3].parse::<usize>().unwrap(), data.len());
    assert!(data.len() <= 256 * 1024);
    finished(0, &STANDARD.encode(data))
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
