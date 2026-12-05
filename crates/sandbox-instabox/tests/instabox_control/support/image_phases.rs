//! Capture-wrapper process replies for the image workload phases.

use std::collections::VecDeque;

use sandbox_runtime_assets::trusted_runtime::image;
use serde_json::Value;

/// Workload output and the wrapper's exit facts for one fake phase.
pub(crate) struct PhaseReply {
    /// Zero bytes that encode the capture length.
    pub(crate) stdout: Vec<u8>,
    /// The shell's status as a JSON number followed by a newline.
    pub(crate) stderr: Vec<u8>,
    /// Exit code of the wrapper process.
    pub(crate) exit_code: i32,
    /// Whether the wrapper exited normally.
    pub(crate) exited: bool,
}

impl PhaseReply {
    /// Scripts a normal wrapper exit with these workload capture facts.
    pub(crate) fn capture(captured_bytes: usize, shell_status: i16) -> Self {
        Self {
            stdout: vec![0; captured_bytes],
            stderr: format!("{shell_status}\n").into_bytes(),
            exit_code: 0,
            exited: true,
        }
    }
}

/// Selects the next phase only for the image capture wrapper's manifest.
pub(super) fn output(phases: &mut VecDeque<PhaseReply>, manifest: &Value) -> Option<PhaseReply> {
    (manifest["command"] == "/usr/bin/python3" && manifest["args"][3] == image::CAPTURE_SOURCE)
        .then(|| {
            phases
                .pop_front()
                .unwrap_or_else(|| PhaseReply::capture(0, 0))
        })
}
