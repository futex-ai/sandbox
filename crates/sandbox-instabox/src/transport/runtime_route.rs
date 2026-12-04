//! Credentialed runtime routes on the validated InstaBox authority.

use std::fmt;

use sandbox_interface::{FILE_TRANSFER_MAX_BYTES, TERMINAL_INPUT_MAX_BYTES};
use sandbox_runtime_assets::trusted_runtime::staged::CHUNK_BYTES;
use url::form_urlencoded;

use crate::{
    error::{Error, Result},
    trusted_runtime::layout::STAGING_ROOT,
};

use super::identifiers::valid_machine_id;

/// Typed runtime routes that accept an exact machine identity.
pub enum RuntimeRoute {
    /// Starts one exec on the machine.
    Exec(String),
}

impl RuntimeRoute {
    pub(super) fn path(&self) -> Result<String> {
        match self {
            Self::Exec(id) if valid_machine_id(id) => Ok(format!("/v1/machines/{id}/exec")),
            Self::Exec(_) => Err(Error::InvalidRequest),
        }
    }
}

impl fmt::Debug for RuntimeRoute {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RuntimeRoute::Exec")
    }
}

/// A native file route scoped to one file in a private staging attempt.
pub struct StagedFile {
    machine: String,
    attempt: String,
    kind: StagedFileKind,
}

enum StagedFileKind {
    Chunk(usize),
    Bundle,
    TerminalInput,
}

impl StagedFile {
    /// Checks that the identifiers can only name one of the attempt's chunks.
    pub fn chunk(machine: &str, attempt: &str, index: usize) -> Result<Self> {
        if index >= FILE_TRANSFER_MAX_BYTES.div_ceil(CHUNK_BYTES) {
            return Err(Error::InvalidRequest);
        }
        Self::new(machine, attempt, StagedFileKind::Chunk(index))
    }

    /// Names the attempt's private bundle.
    pub(crate) fn bundle(machine: &str, attempt: &str) -> Result<Self> {
        Self::new(machine, attempt, StagedFileKind::Bundle)
    }

    /// Names one verified terminal input payload in private staging.
    pub(crate) fn terminal_input(machine: &str, attempt: &str) -> Result<Self> {
        Self::new(machine, attempt, StagedFileKind::TerminalInput)
    }

    fn new(machine: &str, attempt: &str, kind: StagedFileKind) -> Result<Self> {
        if !valid_machine_id(machine)
            || attempt.len() != 32
            || !attempt
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(Error::InvalidRequest);
        }
        Ok(Self {
            machine: machine.to_owned(),
            attempt: attempt.to_owned(),
            kind,
        })
    }

    /// Gives an injected transport the same checked file address as the HTTPS transport.
    #[must_use]
    pub fn view(&self) -> StagedFileView<'_> {
        StagedFileView(self)
    }
}

/// Read-only address of a file in a private staging attempt.
#[derive(Debug)]
pub struct StagedFileView<'a>(&'a StagedFile);

impl StagedFileView<'_> {
    /// Exact provider machine ID.
    #[must_use]
    pub fn machine(&self) -> &str {
        &self.0.machine
    }

    /// Validated attempt ID.
    #[must_use]
    pub fn attempt(&self) -> &str {
        &self.0.attempt
    }

    /// Base name of the private staging file.
    #[must_use]
    pub fn file_name(&self) -> String {
        match self.0.kind {
            StagedFileKind::Chunk(index) => format!("chunk-{index}"),
            StagedFileKind::Bundle => "bundle.json".to_owned(),
            StagedFileKind::TerminalInput => "terminal-input".to_owned(),
        }
    }

    /// Exact native path to use for the transfer.
    #[must_use]
    pub fn native_path(&self) -> String {
        format!("{STAGING_ROOT}/{}/{}", self.attempt(), self.file_name())
    }

    /// Maximum raw upload size for this file.
    #[must_use]
    pub fn upload_limit(&self) -> usize {
        match self.0.kind {
            StagedFileKind::Chunk(_) => CHUNK_BYTES,
            StagedFileKind::Bundle => 2 * 1024 * 1024,
            StagedFileKind::TerminalInput => TERMINAL_INPUT_MAX_BYTES,
        }
    }

    /// Returns the upload route with private mode and the exact expected reply path.
    #[must_use]
    pub fn upload_route(&self) -> (String, String) {
        let path = self.native_path();
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("path", &path)
            .append_pair("mode", "0600")
            .finish();
        (
            format!("/v1/machines/{}/files?{query}", self.machine()),
            path,
        )
    }

    /// Returns the chunk download route and the exact expected reply path.
    pub fn download_route(&self) -> Result<(String, String)> {
        if !matches!(self.0.kind, StagedFileKind::Chunk(_)) {
            return Err(Error::InvalidRequest);
        }
        let path = self.native_path();
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("path", &path)
            .finish();
        Ok((
            format!("/v1/machines/{}/files/content?{query}", self.machine()),
            path,
        ))
    }
}

impl fmt::Debug for StagedFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StagedFile").finish_non_exhaustive()
    }
}
