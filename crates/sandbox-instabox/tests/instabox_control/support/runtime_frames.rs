//! SSE exec frames, exact byte offsets, and release and acknowledgment barriers.

use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::{
    image_phases, runtime_routes,
    runtime_state::{Fault, RuntimeState},
    wire::{Body, Reply, Segment},
};

pub(crate) const WORKLOAD_PID: u32 = 2001;

pub(super) fn attach_exit(code: i32) -> Reply {
    reply(
        vec![segment(
            event("exit", runtime_routes::exit(code)),
            None,
            None,
        )],
        false,
    )
}

pub(super) fn attach(state: &mut RuntimeState, attempt: &str, offset: u64) -> Reply {
    let process = state.attempts.get_mut(attempt).unwrap();
    assert_eq!(offset, process.offset);
    let fault = state.fault;
    if matches!(fault, Fault::HoldBeforeRelease | Fault::Silent) {
        return reply(
            vec![segment(Vec::new(), None, Some(state.opened.clone()))],
            true,
        );
    }
    let mut segments = Vec::new();
    let first = offset == 0;
    if first {
        let hello = child(attempt, "hello", json!({}));
        let message = stdout(attempt, 0, &hello);
        let (head, tail) = message.split_at(11);
        segments.push(segment(head.to_vec(), None, None));
        segments.push(segment(tail.to_vec(), None, Some(state.opened.clone())));
        process.offset += hello.len() as u64;
    }
    let after_release = first.then(|| process.released.clone());
    if fault == Fault::Error {
        segments.push(segment(
            event("error", json!({"error": {"code": "host_unavailable"}})),
            after_release,
            None,
        ));
        return reply(segments, false);
    }
    if fault == Fault::Stderr {
        segments.push(segment(
            event("stderr", json!({"data":"profile noise"})),
            after_release,
            None,
        ));
        return reply(segments, false);
    }
    if fault == Fault::Partial {
        segments.push(segment(
            event("stdout", json!({"data":"{\"version\":1"})),
            after_release,
            None,
        ));
        return reply(segments, false);
    }
    let mut inner = if first {
        let (mut stdout, mut stderr) = (state.stdout.clone(), state.stderr.clone());
        if let Some(value) = process.manifest["envs"]["SANDBOX_PROBE"].as_str() {
            let cwd = process.manifest["cwd"].as_str().unwrap();
            stdout = format!("{cwd}\n{value}").into_bytes();
            stderr = if value == "environment-map" {
                b"separate-stderr".to_vec()
            } else {
                b"stream-stderr".to_vec()
            };
        }
        let (stdout, stderr, exit_code, exited) =
            if let Some(phase) = image_phases::output(&mut state.image.phases, &process.manifest) {
                (phase.stdout, phase.stderr, phase.exit_code, phase.exited)
            } else if let Some(screen) = state.screen.output(&process.manifest) {
                (screen.stdout, screen.stderr, screen.exit_code, state.exited)
            } else {
                (stdout, stderr, state.exit_code, state.exited)
            };
        workload(attempt, fault, stdout, stderr, exit_code, exited)
    } else {
        std::mem::take(&mut process.remaining)
    };
    if fault == Fault::Reconnect && first {
        process.remaining = inner.split_off(inner.len().saturating_sub(7));
    }
    for (index, chunk) in inner.chunks(32 * 1024).enumerate() {
        let identity = if fault == Fault::WrongAttempt {
            "00000000000000000000000000000000"
        } else {
            attempt
        };
        let next = process.offset + u64::from(fault == Fault::OffsetGap);
        let wait = (index == 0).then(|| after_release.clone()).flatten();
        segments.push(segment(stdout(identity, next, chunk), wait, None));
        process.offset += chunk.len() as u64;
    }
    if matches!(fault, Fault::HoldAfterPid | Fault::Backpressure) {
        return reply(segments, true);
    }
    if fault == Fault::Lost {
        segments.push(segment(marker(attempt, process.offset, "lost"), None, None));
        return reply(segments, true);
    }
    let reconnecting = fault == Fault::Reconnect && first;
    let terminal = if reconnecting { "reconnect" } else { "end" };
    let acknowledgment =
        (!reconnecting && fault != Fault::MissingSuccess && fault != Fault::MalformedThenEnd)
            .then(|| process.ack.clone());
    segments.push(segment(
        marker(attempt, process.offset, terminal),
        acknowledgment,
        None,
    ));
    let code = i32::from(fault == Fault::AttachExit);
    segments.push(segment(
        event("exit", runtime_routes::exit(code)),
        None,
        Some(state.ended.clone()),
    ));
    if fault == Fault::AfterExit {
        segments.push(segment(b": ping\n\n".to_vec(), None, None));
    }
    reply(segments, fault == Fault::HoldAfterExit)
}

fn workload(
    attempt: &str,
    fault: Fault,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    code: i32,
    exited: bool,
) -> Vec<u8> {
    let mut bytes = child(attempt, "started", json!({"pid":WORKLOAD_PID}));
    if fault == Fault::Backpressure {
        for _ in 0..200 {
            bytes.extend(child(attempt, "stdout", json!({"data":"eA=="})));
        }
        return bytes;
    }
    for (kind, output) in [("stdout", stdout), ("stderr", stderr)] {
        for part in output.chunks(16 * 1024) {
            bytes.extend(child(attempt, kind, json!({"data":STANDARD.encode(part)})));
        }
    }
    if matches!(fault, Fault::HoldAfterPid | Fault::Lost) {
        return bytes;
    }
    if fault == Fault::MalformedThenEnd {
        bytes.extend_from_slice(b"invalid trusted frame\n");
    }
    bytes.extend(child(
        attempt,
        "exited",
        json!({"exit_code":code, "exited":exited}),
    ));
    if fault != Fault::MissingSuccess {
        bytes.extend(child(attempt, "success", json!({})));
    }
    bytes
}

fn child(attempt: &str, kind: &str, fields: Value) -> Vec<u8> {
    let mut value = json!({"version":1, "attempt":attempt, "kind":kind});
    value
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    line(&value)
}

fn stdout(attempt: &str, offset: u64, bytes: &[u8]) -> Vec<u8> {
    let value = json!({"version":1, "attempt":attempt, "kind":"data", "offset":offset, "data":STANDARD.encode(bytes)});
    frame(&value)
}

fn marker(attempt: &str, offset: u64, kind: &str) -> Vec<u8> {
    frame(&json!({"version":1, "attempt":attempt, "kind":kind, "offset":offset}))
}

fn frame(value: &Value) -> Vec<u8> {
    event(
        "stdout",
        json!({"data":String::from_utf8(line(value)).unwrap()}),
    )
}

fn line(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(value).unwrap();
    bytes.push(b'\n');
    bytes
}

fn event(kind: &str, value: Value) -> Vec<u8> {
    format!("event: {kind}\ndata: {value}\n\n").into_bytes()
}

fn segment(bytes: Vec<u8>, wait: Option<Arc<Notify>>, sent: Option<Arc<Notify>>) -> Segment {
    Segment { bytes, wait, sent }
}

fn reply(segments: Vec<Segment>, stall: bool) -> Reply {
    Reply {
        status: 200,
        headers: vec![("Content-Type".to_owned(), "text/event-stream".to_owned())],
        body: Body::Streaming { segments, stall },
    }
}
