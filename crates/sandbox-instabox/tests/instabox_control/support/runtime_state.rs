//! Runtime state and synchronization barriers for the local TLS fake.

use std::{collections::BTreeMap, sync::Arc};

use serde_json::Value;
use tokio::sync::Notify;

use super::file_state::FileState;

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
    Pings,
    HoldAfterExit,
}

#[derive(Default)]
pub(super) struct Process {
    pub(super) manifest: Value,
    pub(super) released: Arc<Notify>,
    pub(super) ack: Arc<Notify>,
    pub(super) remaining: Vec<u8>,
    pub(super) offset: u64,
    pub(super) chunks: BTreeMap<usize, Vec<u8>>,
    pub(super) payload: Option<Vec<u8>>,
}

pub(crate) struct RuntimeState {
    pub(crate) logs: BTreeMap<String, Value>,
    pub(super) attempts: BTreeMap<String, Process>,
    pub(crate) manifests: Vec<Value>,
    pub(crate) actions: Vec<&'static str>,
    pub(crate) files: FileState,
    pub(crate) offsets: Vec<u64>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) exit_code: i32,
    pub(crate) exited: bool,
    pub(crate) boundary_exit: i32,
    pub(crate) fault: Fault,
    pub(crate) opened: Arc<Notify>,
    pub(crate) released: Arc<Notify>,
    pub(crate) ended: Arc<Notify>,
    pub(crate) terminated: Arc<Notify>,
    pub(crate) cleaned: Arc<Notify>,
    pub(crate) ping: Arc<Notify>,
    pub(crate) ping_sent: Arc<Notify>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            logs: BTreeMap::new(),
            attempts: BTreeMap::new(),
            manifests: Vec::new(),
            actions: Vec::new(),
            files: FileState::default(),
            offsets: Vec::new(),
            stdout: b"stdout".to_vec(),
            stderr: b"stderr".to_vec(),
            exit_code: 0,
            exited: true,
            boundary_exit: 0,
            fault: Fault::None,
            opened: Arc::new(Notify::new()),
            released: Arc::new(Notify::new()),
            ended: Arc::new(Notify::new()),
            terminated: Arc::new(Notify::new()),
            cleaned: Arc::new(Notify::new()),
            ping: Arc::new(Notify::new()),
            ping_sent: Arc::new(Notify::new()),
        }
    }
}

impl RuntimeState {
    /// Counts retained bundles, chunks, and assembled payloads by attempt.
    pub(crate) fn active_attempts(&self) -> usize {
        self.attempts.len()
    }
}
