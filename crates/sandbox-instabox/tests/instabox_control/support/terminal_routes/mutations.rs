//! Terminal input, close, and restored cleanup effects in the local fixture.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_runtime_assets::trusted_runtime::{exit_codes, staged::digest};
use serde_json::{Value, json};

use super::{
    CapturedRequest, Reply, RuntimeState, STORAGE, Terminals, boot, finished, key, log_key,
    matches_selector, with_stdout,
};

pub(super) fn input(
    state: &mut RuntimeState,
    machine: &str,
    attempt: &str,
    manifest: &Value,
    request: &CapturedRequest,
    argument: &str,
) -> Reply {
    let argument = argument.trim_matches('\'');
    let inline = argument.strip_prefix("stdin:");
    let budget_ms = inline.unwrap_or(argument).parse::<u64>().unwrap();
    let timeout = request.body["timeoutSeconds"].as_u64().unwrap() * 1000;
    assert!((1..=27_000).contains(&budget_ms));
    assert!(budget_ms <= timeout - 4_000);
    if let Some(reply) = state.terminals.input_blocked.take() {
        return reply;
    }
    let staged = &mut state.attempts.get_mut(attempt).unwrap().terminal_input;
    let bytes = if inline.is_some() {
        assert!(staged.is_none());
        let Some(stdin) = request.body["stdin"].as_str() else {
            return finished(exit_codes::STAGED_PAYLOAD_INVALID);
        };
        let Ok(bytes) = STANDARD.decode(stdin) else {
            return finished(exit_codes::STAGED_PAYLOAD_INVALID);
        };
        bytes
    } else {
        assert!(request.body.get("stdin").is_none());
        let Some(bytes) = staged.take() else {
            return finished(exit_codes::STAGED_PAYLOAD_INVALID);
        };
        bytes
    };
    if bytes.len() as u64 != manifest["expected_size"]
        || digest(&bytes) != manifest["expected_digest"]
    {
        return finished(exit_codes::STAGED_PAYLOAD_INVALID);
    }
    let key = key(machine, manifest);
    let Some(record) = state.terminals.records.get(&key) else {
        return finished(exit_codes::NOT_FOUND);
    };
    if state.terminals.input_conflict
        || !matches_selector(manifest, &record.wire)
        || record.wire["state"] != "ready"
        || record.wire["boot_id"] != boot(&state.terminals)
    {
        return finished(exit_codes::FAILED);
    }
    if state.terminals.input_expired {
        return finished(exit_codes::TERMINAL_INPUT_EXPIRED);
    }
    let output = state
        .files
        .contents
        .get_mut(&log_key(machine, &key.1))
        .unwrap();
    let echo = if bytes == b"printf '%s%s\\n' 'terminal-' 'conformance-ready'\n" {
        b"terminal-conformance-ready\r\n".as_slice()
    } else {
        &bytes
    };
    output.extend_from_slice(&echo[..echo.len().min(record.limit.saturating_sub(output.len()))]);
    state.terminals.inputs.push(bytes);
    state
        .terminals
        .input_reply
        .take()
        .unwrap_or_else(|| with_stdout(0, "{}\n"))
}

pub(super) fn close(state: &mut Terminals, machine: &str, manifest: &Value) -> Reply {
    if let Some(reply) = state.close_reply.take() {
        return reply;
    }
    let Some(record) = state.records.get_mut(&key(machine, manifest)) else {
        return finished(exit_codes::NOT_FOUND);
    };
    if !matches_selector(manifest, &record.wire) {
        return finished(exit_codes::FAILED);
    }
    record.wire["state"] = json!("exited");
    finished(0)
}

pub(super) fn restore(state: &mut RuntimeState, machine: &str, manifest: &Value) -> Reply {
    assert_eq!(manifest["drive_directory"], "/tmp/sandbox-drive");
    assert_eq!(manifest["drive_mount"], "/drives/me");
    assert_eq!(
        manifest["tag_prefix"],
        super::super::terminal_fixture::PREFIX
    );
    if let Some(override_reply) = state.terminals.cleanup_reply.take() {
        return override_reply;
    }
    state.terminals.storage.remove(machine);
    state.terminals.records.retain(|(id, _), _| id != machine);
    state
        .files
        .contents
        .retain(|(id, root, _), _| id != machine || root != STORAGE);
    finished(0)
}
