//! Typed private manifests and exact trusted helper source identities.

use std::{collections::BTreeMap, num::NonZeroU32};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{OperationId, TerminalId};
use serde::Serialize;
use uuid::Uuid;

use super::staged::StagedPayload;

/// Immutable private command or file operation data.
#[derive(Clone, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub(crate) enum Manifest {
    Process {
        command: String,
        args: Vec<String>,
        cwd: Option<String>,
        envs: BTreeMap<String, String>,
        timeout_ms: u64,
    },
    Read {
        root: String,
        path: String,
        offset: u64,
        max_bytes: usize,
    },
    Write {
        root: String,
        path: String,
        #[serde(flatten)]
        payload: StagedPayload,
        retain_fence: bool,
    },
    TerminalInit {
        storage: &'static str,
    },
    TerminalSupervise {
        storage: &'static str,
        terminal_id: TerminalId,
        operation_id: OperationId,
        log_limit: usize,
        cwd: Option<String>,
        tag_prefix: String,
    },
    TerminalIdentity {
        storage: &'static str,
        terminal_id: TerminalId,
        #[serde(skip_serializing_if = "Option::is_none")]
        operation_id: Option<OperationId>,
        #[serde(skip_serializing_if = "Option::is_none")]
        expected: Option<TerminalSelector>,
        tag_prefix: String,
    },
    TerminalInput {
        storage: &'static str,
        terminal_id: TerminalId,
        expected: TerminalSelector,
        tag_prefix: String,
        #[serde(flatten)]
        payload: StagedPayload,
    },
    TerminalClose {
        storage: &'static str,
        terminal_id: TerminalId,
        expected: TerminalSelector,
        tag_prefix: String,
    },
    TerminalRestoreCleanup {
        storage: &'static str,
        drive_directory: &'static str,
        drive_mount: &'static str,
        tag_prefix: String,
    },
}

/// Boot and process identity checked by the trusted terminal helpers.
#[derive(Clone, Eq, PartialEq, Serialize)]
pub(crate) struct TerminalSelector {
    pub(crate) boot_id: Uuid,
    pub(crate) pid: NonZeroU32,
    pub(crate) start: String,
}

#[derive(Serialize)]
pub(crate) struct Bundle {
    pub(crate) version: u8,
    pub(crate) attempt: String,
    pub(crate) workload_user: String,
    pub(crate) workspace: &'static str,
    pub(crate) manifest: Manifest,
    pub(crate) sources: BTreeMap<&'static str, String>,
}

impl Bundle {
    pub(crate) fn new(attempt: String, workload_user: String, manifest: Manifest) -> Self {
        Self {
            version: 1,
            attempt,
            workload_user,
            workspace: "/workspace",
            manifest,
            sources: BTreeMap::from([
                ("common", STANDARD.encode(include_str!("helpers/common.py"))),
                (
                    "process",
                    STANDARD.encode(include_str!("helpers/process.py")),
                ),
                ("files", STANDARD.encode(include_str!("helpers/files.py"))),
                (
                    "writer",
                    STANDARD.encode(sandbox_runtime_assets::REGULAR_FILE_WRITE),
                ),
                (
                    "cleanup",
                    STANDARD.encode(sandbox_runtime_assets::REGULAR_FILE_CLEANUP),
                ),
                (
                    "terminal_storage",
                    STANDARD.encode(include_str!("helpers/terminal_storage.py")),
                ),
                (
                    "terminal_identity",
                    STANDARD.encode(include_str!("helpers/terminal_identity.py")),
                ),
                (
                    "terminal_pty",
                    STANDARD.encode(include_str!("helpers/terminal_pty.py")),
                ),
                (
                    "terminal",
                    STANDARD.encode(include_str!("helpers/terminal.py")),
                ),
                (
                    "terminal_control",
                    STANDARD.encode(include_str!("helpers/terminal_control.py")),
                ),
                (
                    "terminal_cleanup",
                    STANDARD.encode(include_str!("helpers/terminal_cleanup.py")),
                ),
            ]),
        }
    }
}
