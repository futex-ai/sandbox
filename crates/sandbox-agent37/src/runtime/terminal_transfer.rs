//! Controller-side terminal input staging and verified transcript download.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{BackendFileContent, TERMINAL_INPUT_MAX_BYTES};
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::ExecUser,
    trusted_runtime::{
        command::staged_path,
        staged::{CHUNK_BYTES, ReadResult, digest},
    },
};

use super::{Attempt, command};

/// Raw input bytes that fit in one base64 exec command.
pub(crate) const TERMINAL_STAGE_CHUNK: usize = 64 * 1024;
/// Raw transcript bytes that fit in one base64 exec reply.
pub(crate) const TERMINAL_DOWNLOAD_WINDOW: usize = 256 * 1024;

const _: () = assert!(TERMINAL_DOWNLOAD_WINDOW <= CHUNK_BYTES);
const _: () = assert!(TERMINAL_INPUT_MAX_BYTES <= CHUNK_BYTES);

const STAGE_INPUT: &str = concat!(
    include_str!("helpers/terminal_stage.py"),
    include_str!("helpers/terminal_input_stage.py"),
);
const DOWNLOAD: &str = concat!(
    include_str!("helpers/terminal_stage.py"),
    include_str!("helpers/terminal_download.py"),
);

impl Attempt {
    /// Stages the exact input under its final name only after digest verification.
    pub(crate) async fn stage_terminal_input(&self, bytes: &[u8], cutoff: Instant) -> Result<()> {
        let path = staged_path(&self.layout()?, &self.id, "");
        let directory = path.trim_end_matches('/');
        let total = bytes.len().to_string();
        let digest = digest(bytes);
        let chunks = bytes.chunks(TERMINAL_STAGE_CHUNK);
        let empty = bytes.is_empty().then_some(bytes);
        for (index, chunk) in chunks.chain(empty).enumerate() {
            let offset = (index * TERMINAL_STAGE_CHUNK).to_string();
            let encoded = STANDARD.encode(chunk);
            let command = command::python(
                STAGE_INPUT,
                &[directory, &offset, &total, &digest, &encoded],
                false,
            );
            let output = self
                .exec
                .run(&self.target, &command, ExecUser::Controller, cutoff)
                .await?;
            if !output.empty_success() {
                return Err(Error::InvalidExecReply);
            }
        }
        Ok(())
    }

    /// Returns only the range that matches the pinned export header and digest.
    pub(crate) async fn download_terminal_export(
        &self,
        header: &str,
        offset: u64,
        maximum: usize,
        cutoff: Instant,
    ) -> Result<BackendFileContent> {
        if !header.trim_start().starts_with('{') {
            return Err(Error::InvalidExecReply);
        }
        let Ok(export) = ReadResult::decode(header.as_bytes(), &self.id, offset, maximum) else {
            return Err(Error::InvalidExecReply);
        };
        let mut bytes = Vec::new();
        for length in export.chunk_lengths() {
            let Ok(length) = length else {
                return Err(Error::InvalidExecReply);
            };
            let chunk = self.download_terminal_chunk(length, cutoff).await?;
            if ReadResult::append_chunk(&mut bytes, chunk, length).is_err() {
                return Err(Error::InvalidExecReply);
            }
        }
        match export.finish(bytes) {
            Ok(content) => Ok(content),
            Err(_) => Err(Error::InvalidExecReply),
        }
    }

    async fn download_terminal_chunk(&self, length: usize, cutoff: Instant) -> Result<Vec<u8>> {
        let path = staged_path(&self.layout()?, &self.id, "");
        let command = command::python(
            DOWNLOAD,
            &[
                path.trim_end_matches('/'),
                "chunk-0",
                "0",
                &length.to_string(),
            ],
            false,
        );
        let output = self
            .exec
            .run(&self.target, &command, ExecUser::Controller, cutoff)
            .await?;
        if output.exit_code != 0
            || !output.no_diagnostics()
            || output.stdout.len() != length.div_ceil(3) * 4
        {
            return Err(Error::InvalidExecReply);
        }
        match STANDARD.decode(output.stdout) {
            Ok(bytes) => Ok(bytes),
            Err(_) => Err(Error::InvalidExecReply),
        }
    }
}
