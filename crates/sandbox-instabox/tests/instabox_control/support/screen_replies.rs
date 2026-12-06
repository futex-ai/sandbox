//! Screen replies selected by the exact staged workload command and arguments.

use std::collections::VecDeque;

use sandbox_runtime_assets::trusted_runtime::{
    SCREEN_RESIZE_SUPERVISOR, screen_resize::SUPERVISOR_PROGRAM,
};
use serde_json::Value;

/// Output and exit code of a fake screen helper call.
#[derive(Default)]
pub(crate) struct ScreenReply {
    /// Workload standard output.
    pub(crate) stdout: Vec<u8>,
    /// Workload standard error.
    pub(crate) stderr: Vec<u8>,
    /// Workload exit status. The runtime fixture supplies the normal-exit flag.
    pub(crate) exit_code: i32,
}

/// Independent reply queues for the three screen helper actions.
#[derive(Default)]
pub(crate) struct ScreenReplies {
    /// Configured helper path used by ensure and capability discovery.
    pub(crate) helper: Option<&'static str>,
    /// Replies to ensure calls.
    pub(crate) ensure: VecDeque<ScreenReply>,
    /// Replies to capability discovery calls.
    pub(crate) capabilities: VecDeque<ScreenReply>,
    /// Replies to calls of the shipped resize supervisor.
    pub(crate) resize: VecDeque<ScreenReply>,
}

impl ScreenReplies {
    pub(super) fn output(&mut self, manifest: &Value) -> Option<ScreenReply> {
        let command = manifest["command"].as_str()?;
        let args = manifest["args"].as_array()?;
        if command == SUPERVISOR_PROGRAM && manifest["args"][3] == SCREEN_RESIZE_SUPERVISOR {
            return self.resize.pop_front();
        }
        if command != self.helper? {
            return None;
        }
        match args.as_slice() {
            [action] if action == "ensure" => self.ensure.pop_front(),
            [action] if action == "capabilities" => self.capabilities.pop_front(),
            _ => None,
        }
    }
}
