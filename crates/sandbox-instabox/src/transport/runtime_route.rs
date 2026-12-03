//! Credentialed runtime routes on the validated InstaBox authority.

use std::fmt;

use sandbox_interface::FILE_TRANSFER_MAX_BYTES;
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

/// A native file route scoped to one chunk in a private staging attempt.
pub struct StagedChunk {
    machine: String,
    attempt: String,
    index: usize,
}

impl StagedChunk {
    /// Checks that the identifiers can only name one of the attempt's chunks.
    pub fn new(machine: &str, attempt: &str, index: usize) -> Result<Self> {
        if !valid_machine_id(machine)
            || attempt.len() != 32
            || !attempt
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            || index >= FILE_TRANSFER_MAX_BYTES.div_ceil(CHUNK_BYTES)
        {
            return Err(Error::InvalidRequest);
        }
        Ok(Self {
            machine: machine.to_owned(),
            attempt: attempt.to_owned(),
            index,
        })
    }

    pub(super) fn native_path(&self) -> String {
        format!("{STAGING_ROOT}/{}/chunk-{}", self.attempt, self.index)
    }

    pub(super) fn upload_route(&self) -> (String, String) {
        let path = self.native_path();
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("path", &path)
            .append_pair("mode", "0600")
            .finish();
        (format!("/v1/machines/{}/files?{query}", self.machine), path)
    }

    pub(super) fn download_route(&self) -> (String, String) {
        let path = self.native_path();
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("path", &path)
            .finish();
        (
            format!("/v1/machines/{}/files/content?{query}", self.machine),
            path,
        )
    }
}

impl fmt::Debug for StagedChunk {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StagedChunk")
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}
