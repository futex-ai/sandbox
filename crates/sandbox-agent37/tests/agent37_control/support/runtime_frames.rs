//! Scripted, offset-addressed replies for the detached process reader.

use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::{runtime_routes::finished, runtime_state::Process, screen_frames, wire::Reply};

#[derive(Clone)]
pub(crate) enum Frame {
    Start(u32),
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    Exit(i32, bool),
    Success,
    Raw(Vec<u8>),
}

#[derive(Clone, Copy)]
pub(crate) enum PollStatus {
    Running,
    Ended,
    Failed,
}

#[derive(Clone)]
pub(crate) struct PollStep {
    pub(crate) frames: Vec<Frame>,
    pub(crate) status: PollStatus,
    pub(crate) wait: Option<Arc<Notify>>,
    pub(crate) disconnected: Option<Arc<Notify>>,
    pub(crate) incorrect_offset: bool,
}

impl PollStep {
    pub(crate) fn running(frames: Vec<Frame>) -> Self {
        Self {
            frames,
            status: PollStatus::Running,
            wait: None,
            disconnected: None,
            incorrect_offset: false,
        }
    }

    pub(crate) fn gated(mut self, wait: Arc<Notify>) -> Self {
        self.wait = Some(wait);
        self
    }
}

pub(super) fn poll(process: &mut Process, attempt: &str, offset: u64) -> Reply {
    assert_eq!(offset, process.offset);
    if offset == 0 && !process.released {
        assert!(!process.hello);
        process.hello = true;
        let mut data = Vec::new();
        emit(&mut data, attempt, "hello", json!({}));
        process.offset += data.len() as u64;
        return reply(offset, &data, PollStatus::Running);
    }
    assert!(process.released);
    let Some(step) = process.polls.pop_front() else {
        return if process.acked {
            reply(offset, &[], PollStatus::Ended)
        } else {
            Reply::stall(200)
        };
    };
    let mut data = Vec::new();
    for frame in step.frames {
        match frame {
            Frame::Start(pid) => emit(&mut data, attempt, "started", json!({"pid": pid})),
            Frame::Stdout(bytes) => emit(
                &mut data,
                attempt,
                "stdout",
                json!({"data": STANDARD.encode(bytes)}),
            ),
            Frame::Stderr(bytes) => emit(
                &mut data,
                attempt,
                "stderr",
                json!({"data": STANDARD.encode(bytes)}),
            ),
            Frame::Exit(code, exited) => emit(
                &mut data,
                attempt,
                "exited",
                json!({"exit_code": code, "exited": exited}),
            ),
            Frame::Success => emit(&mut data, attempt, "success", json!({})),
            Frame::Raw(bytes) => data.extend_from_slice(&bytes),
        }
    }
    process.offset += data.len() as u64;
    reply(
        offset + u64::from(step.incorrect_offset),
        &data,
        step.status,
    )
    .after(step.wait)
    .report_disconnect(step.disconnected)
}

pub(super) fn default_polls(
    manifest: &Value,
    capability_polls: Option<&[PollStep]>,
) -> Vec<PollStep> {
    let argv = manifest["args"].as_array().unwrap();
    if let Some(polls) = screen_frames::polls(argv, capability_polls) {
        return polls;
    }
    let bin = argv[5].as_str().unwrap();
    let cwd = argv[4].as_str().unwrap();
    let env = manifest["envs"]["SANDBOX_PROBE"].as_str().unwrap_or("");
    let frames = if bin == "/bin/sh" && argv.get(6).and_then(Value::as_str) == Some("-c") {
        let script = argv[7].as_str().unwrap();
        let stderr: &[u8] = if script.contains("stream-stderr") {
            b"stream-stderr".as_slice()
        } else if script.contains("separate-stderr") {
            b"separate-stderr"
        } else {
            b""
        };
        vec![
            Frame::Start(123),
            Frame::Stdout(format!("{cwd}\n{env}").into_bytes()),
            Frame::Stderr(stderr.to_vec()),
            Frame::Exit(0, true),
            Frame::Success,
        ]
    } else {
        vec![Frame::Start(123), Frame::Exit(0, true), Frame::Success]
    };
    vec![PollStep::running(frames)]
}

fn reply(offset: u64, data: &[u8], status: PollStatus) -> Reply {
    let status = match status {
        PollStatus::Running => "running",
        PollStatus::Ended => "ended",
        PollStatus::Failed => "failed",
    };
    finished(
        0,
        &json!({"offset": offset, "data": STANDARD.encode(data), "status": status}).to_string(),
    )
}

fn emit(data: &mut Vec<u8>, attempt: &str, kind: &str, mut fields: Value) {
    fields["version"] = json!(1);
    fields["attempt"] = json!(attempt);
    fields["kind"] = json!(kind);
    serde_json::to_writer(&mut *data, &fields).unwrap();
    data.push(b'\n');
}
