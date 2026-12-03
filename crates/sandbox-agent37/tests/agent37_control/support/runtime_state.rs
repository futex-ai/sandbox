//! Attempt state, named exec results, and fault scripts for the local provider.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::Value;

use super::{
    runtime_files::{FileFixture, FileStaging},
    runtime_frames::PollStep,
    runtime_routes::Action,
    terminal_routes::Terminals,
    terminal_transfers::TerminalStaging,
    wire::Reply,
};

pub(crate) enum Fault {
    Reply(Reply),
    Status(&'static str, Reply),
    DispatchedReply(Reply),
    After(Reply),
    FileCode(i32),
    FileWrongAction,
    FileArray,
    LostResult,
    GatewayTimeout,
    Waking,
    Repeat(Reply),
}

#[derive(Default)]
pub(super) struct Process {
    pub(super) offset: u64,
    pub(super) hello: bool,
    pub(super) released: bool,
    pub(super) acked: bool,
    pub(super) polls: VecDeque<PollStep>,
}

#[derive(Default)]
pub(super) struct Attempt {
    pub(super) bytes: Vec<u8>,
    pub(super) manifest: Option<Value>,
    pub(super) digest: Option<String>,
    pub(super) process: Option<Process>,
    pub(super) terminal: TerminalStaging,
    pub(super) files: FileStaging,
}

#[derive(Default)]
pub(super) struct RuntimeState {
    pub(super) calls: Vec<Action>,
    pub(super) actions: Vec<Action>,
    pub(super) port_guard_arguments: Vec<Vec<String>>,
    pub(super) faults: VecDeque<(Action, Fault)>,
    pub(super) waking: BTreeSet<String>,
    pub(super) polls: Option<Vec<PollStep>>,
    pub(super) capability_polls: Option<Vec<PollStep>>,
    pub(super) named: BTreeMap<(String, String), (Vec<u8>, Reply)>,
    pub(super) attempts: BTreeMap<String, Attempt>,
    pub(super) uploaded_bundles: Vec<Value>,
    pub(super) terminals: Terminals,
    pub(super) files: FileFixture,
}
