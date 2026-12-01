//! Typed private manifests and exact trusted helper source identities.

use std::{collections::BTreeMap, num::NonZeroU32};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{OperationId, TerminalId};
use serde::Serialize;
use uuid::Uuid;

use crate::{REGULAR_FILE_CLEANUP, REGULAR_FILE_WRITE};

use super::{layout::RuntimeLayout, staged::StagedPayload};

/// Immutable private command or file operation data.
#[derive(Clone, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Manifest {
    /// Direct-argv workload process.
    Process {
        /// Executable to launch.
        command: String,
        /// Arguments after argv zero.
        args: Vec<String>,
        /// Working directory when it differs from the workspace.
        cwd: Option<String>,
        /// Environment entries supplied to the process.
        envs: BTreeMap<String, String>,
        /// Maximum execution time in milliseconds.
        timeout_ms: u64,
    },
    /// Ranged regular-file export.
    Read {
        /// Absolute root directory that bounds the lookup.
        root: String,
        /// Relative file path below the root.
        path: String,
        /// Starting byte position.
        offset: u64,
        /// Maximum number of bytes to export.
        max_bytes: usize,
    },
    /// Verified atomic regular-file replacement.
    Write {
        /// Absolute root directory that bounds the lookup.
        root: String,
        /// Relative file path below the root.
        path: String,
        /// Expected length and digest of the staged file.
        #[serde(flatten)]
        payload: StagedPayload,
        /// Whether reconciliation keeps its trusted fence.
        retain_fence: bool,
    },
    /// Initialize trusted terminal storage.
    TerminalInit {
        /// Absolute terminal storage directory.
        storage: String,
    },
    /// Start a terminal and publish its durable identity.
    TerminalSupervise {
        /// Absolute terminal storage directory.
        storage: String,
        /// Durable terminal identifier.
        terminal_id: TerminalId,
        /// Operation authorized to create this terminal.
        operation_id: OperationId,
        /// Maximum retained transcript size in bytes.
        log_limit: usize,
        /// Initial shell directory when it differs from the workspace.
        cwd: Option<String>,
        /// Adapter's terminal discovery tag prefix.
        tag_prefix: String,
    },
    /// Read and verify a terminal identity and state.
    TerminalIdentity {
        /// Absolute terminal storage directory.
        storage: String,
        /// Durable terminal identifier.
        terminal_id: TerminalId,
        /// Required creation operation when known.
        #[serde(skip_serializing_if = "Option::is_none")]
        operation_id: Option<OperationId>,
        /// Required process identity when resolving a known terminal.
        #[serde(skip_serializing_if = "Option::is_none")]
        expected: Option<TerminalSelector>,
        /// Adapter's terminal discovery tag prefix.
        tag_prefix: String,
    },
    /// Deliver verified staged bytes to an identified terminal.
    TerminalInput {
        /// Absolute terminal storage directory.
        storage: String,
        /// Durable terminal identifier.
        terminal_id: TerminalId,
        /// Required identity of the receiving supervisor.
        expected: TerminalSelector,
        /// Adapter's terminal discovery tag prefix.
        tag_prefix: String,
        /// Expected length and digest of the staged input.
        #[serde(flatten)]
        payload: StagedPayload,
    },
    /// Close an identified terminal and retain its record.
    TerminalClose {
        /// Absolute terminal storage directory.
        storage: String,
        /// Durable terminal identifier.
        terminal_id: TerminalId,
        /// Required identity of the supervisor to close.
        expected: TerminalSelector,
        /// Adapter's terminal discovery tag prefix.
        tag_prefix: String,
    },
    /// Remove inherited terminal and drive state after restoration.
    TerminalRestoreCleanup {
        /// Absolute terminal storage directory.
        storage: String,
        /// Directory that held the inherited drive state.
        drive_directory: String,
        /// Absolute path to the inherited drive mount.
        drive_mount: String,
        /// Adapter's terminal discovery tag prefix.
        tag_prefix: String,
    },
}

/// Boot and process identity checked by the trusted terminal helpers.
#[derive(Clone, Eq, PartialEq, Serialize)]
pub struct TerminalSelector {
    /// Boot that started the supervisor.
    pub boot_id: Uuid,
    /// Process ID of the supervisor.
    pub pid: NonZeroU32,
    /// Canonical decimal Linux process start tick.
    pub start: String,
}

/// Digest-bound request and trusted source map for one attempt.
#[derive(Serialize)]
pub struct Bundle<'a> {
    version: u8,
    attempt: String,
    workload_user: String,
    workspace: String,
    manifest: Manifest,
    sources: BTreeMap<&'static str, String>,
    write_temp_prefix: &'a str,
    terminal_schema: &'a str,
    terminal_process_name: &'a str,
}

impl<'a> Bundle<'a> {
    /// Builds the versioned request with the adapter's checked layout.
    pub fn new(
        layout: &RuntimeLayout<'a>,
        attempt: String,
        workload_user: String,
        manifest: Manifest,
    ) -> Self {
        let layout = layout.parameters();
        Self {
            version: 1,
            attempt,
            workload_user,
            workspace: layout.workspace.to_owned(),
            manifest,
            sources: source_map(),
            write_temp_prefix: layout.write_temp_prefix,
            terminal_schema: layout.terminal_schema,
            terminal_process_name: layout.terminal_process_name,
        }
    }
}

/// Returns the encoded Python sources keyed by the bundle loader's names.
pub fn source_map() -> BTreeMap<&'static str, String> {
    [
        ("common", include_str!("helpers/common.py")),
        ("process", include_str!("helpers/process.py")),
        ("files", include_str!("helpers/files.py")),
        ("writer", REGULAR_FILE_WRITE),
        ("cleanup", REGULAR_FILE_CLEANUP),
        (
            "terminal_storage",
            include_str!("helpers/terminal_storage.py"),
        ),
        (
            "terminal_identity",
            include_str!("helpers/terminal_identity.py"),
        ),
        ("terminal_pty", include_str!("helpers/terminal_pty.py")),
        ("terminal", include_str!("helpers/terminal.py")),
        (
            "terminal_control",
            include_str!("helpers/terminal_control.py"),
        ),
        (
            "terminal_cleanup",
            include_str!("helpers/terminal_cleanup.py"),
        ),
    ]
    .into_iter()
    .map(|(name, source)| (name, STANDARD.encode(source)))
    .collect()
}
