//! Runtime state and synchronization barriers for the local TLS fake.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use sandbox_runtime_assets::trusted_runtime::staged::digest;
use serde_json::Value;
use tokio::sync::Notify;

use super::{
    file_state::FileState, image_routes::ImageState, port_routes::PortState,
    screen_replies::ScreenReplies, terminal_routes::Terminals, wire::ReplyHold,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Fault {
    #[default]
    None,
    MissingSuccess,
    OffsetGap,
    WrongAttempt,
    AfterExit,
    AttachExit,
    Error,
    Stderr,
    Partial,
    MalformedThenEnd,
    Reconnect,
    Lost,
    Backpressure,
    HoldAfterPid,
    HoldBeforeRelease,
    Silent,
    HoldAfterExit,
}

#[derive(Default)]
pub(super) struct Process {
    pub(super) manifest: Value,
    pub(super) digest: Option<String>,
    pub(super) released: Arc<Notify>,
    pub(super) ack: Arc<Notify>,
    pub(super) remaining: Vec<u8>,
    pub(super) offset: u64,
    pub(super) chunks: BTreeMap<usize, Vec<u8>>,
    pub(super) payload: Option<Vec<u8>>,
    pub(super) terminal_input: Option<Vec<u8>>,
    pub(super) terminal_controller_ancestor: bool,
}

/// Virtual delays to apply before the fake server sends an exec reply.
pub(crate) struct ExecReplyDelays {
    pub(crate) bootstrap: Duration,
    pub(crate) other: Duration,
}

pub(crate) struct RuntimeState {
    pub(crate) logs: BTreeMap<String, Value>,
    pub(super) attempts: BTreeMap<String, Process>,
    pub(crate) manifests: Vec<Value>,
    pub(crate) actions: Vec<&'static str>,
    pub(crate) files: FileState,
    /// Configured image helper and workload phase replies.
    pub(crate) image: ImageState,
    /// Replies selected by the screen workload's manifest.
    pub(crate) screen: ScreenReplies,
    pub(crate) ports: PortState,
    pub(crate) terminals: Terminals,
    pub(crate) offsets: Vec<u64>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) exit_code: i32,
    pub(crate) exited: bool,
    pub(crate) boundary_exit: i32,
    pub(crate) fault: Fault,
    /// Advances a manually paused clock before sending each exec reply.
    pub(crate) exec_reply_delays: Option<ExecReplyDelays>,
    /// Holds the next clean reply and leaves its staging for abandon.
    pub(crate) cleanup_hold: Option<ReplyHold>,
    /// Holds the next streaming reply before the server writes its headers.
    pub(crate) stream_headers_hold: Option<ReplyHold>,
    pub(crate) opened: Arc<Notify>,
    pub(crate) ended: Arc<Notify>,
    pub(crate) terminated: Arc<Notify>,
    pub(crate) cleaned: Arc<Notify>,
    /// Signals after the fake handles any request.
    pub(crate) handled: Arc<Notify>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            logs: BTreeMap::new(),
            attempts: BTreeMap::new(),
            manifests: Vec::new(),
            actions: Vec::new(),
            files: FileState::default(),
            image: ImageState::default(),
            screen: ScreenReplies::default(),
            ports: PortState::default(),
            terminals: Terminals::default(),
            offsets: Vec::new(),
            stdout: b"stdout".to_vec(),
            stderr: b"stderr".to_vec(),
            exit_code: 0,
            exited: true,
            boundary_exit: 0,
            fault: Fault::None,
            exec_reply_delays: None,
            cleanup_hold: None,
            stream_headers_hold: None,
            opened: Arc::new(Notify::new()),
            ended: Arc::new(Notify::new()),
            terminated: Arc::new(Notify::new()),
            cleaned: Arc::new(Notify::new()),
            handled: Arc::new(Notify::new()),
        }
    }
}

impl RuntimeState {
    pub(super) fn record_bundle(&mut self, attempt: &str, bytes: &[u8]) {
        let bundle: Value = serde_json::from_slice(bytes).unwrap();
        assert_eq!(bundle["attempt"], attempt);
        let manifest = bundle["manifest"].clone();
        let prepared = self.attempts.get_mut(attempt).unwrap();
        assert!(prepared.manifest.is_null());
        prepared.manifest = manifest.clone();
        prepared.digest = Some(digest(bytes));
        assert_eq!(bundle["workload_user"], "sandbox-workload");
        prepared.terminal_controller_ancestor = bundle["terminal_controller_ancestor"] == true;
        self.manifests.push(manifest);
    }

    /// Counts retained bundles, chunks, and assembled payloads by attempt.
    pub(crate) fn active_attempts(&self) -> usize {
        self.attempts.len()
    }

    /// Counts bytes staged for chunk transfer across all active attempts.
    pub(crate) fn staged_chunk_bytes(&self) -> usize {
        self.attempts
            .values()
            .flat_map(|attempt| attempt.chunks.values())
            .map(Vec::len)
            .sum()
    }
}
