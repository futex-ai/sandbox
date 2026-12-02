//! Controller-side terminal input staging and verified root transcript download.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{BackendFileContent, TERMINAL_INPUT_MAX_BYTES};
use sha2::{Digest, Sha256};
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::{ExecUser, MAX_COMMAND_BYTES},
    trusted_runtime::{
        command::staged_path,
        staged::{CHUNK_BYTES, ReadResult},
    },
};

use super::{Attempt, command, file::DOWNLOAD_PIECE, reader};

/// Raw input bytes that fit in one base64 exec command.
pub(crate) const TERMINAL_STAGE_CHUNK: usize = 64 * 1024;
const _: () = assert!(DOWNLOAD_PIECE <= CHUNK_BYTES);
const _: () = assert!(TERMINAL_INPUT_MAX_BYTES <= CHUNK_BYTES);
const KEY_BYTES: usize = 32;
const INPUT_DOMAIN: &[u8] = b"sandbox-terminal-input";

const STAGE_INPUT: &str = concat!(
    include_str!("helpers/terminal_stage.py"),
    include_str!("helpers/terminal_input_stage.py"),
);
impl Attempt {
    /// Stages verified input and returns its keyed digest for the root wrapper.
    pub(crate) async fn stage_terminal_input(
        &self,
        bytes: &[u8],
        cutoff: Instant,
    ) -> Result<String> {
        let path = staged_path(&self.layout()?, &self.id, "");
        let directory = path.trim_end_matches('/');
        let key = self.terminal_input_key(directory, cutoff).await?;
        let total = bytes.len().to_string();
        let digest: String = Sha256::new()
            .chain_update(key)
            .chain_update(bytes)
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let command = |offset: &str, encoded: &str| {
            command::python(
                STAGE_INPUT,
                &[directory, offset, &total, &digest, encoded],
                false,
            )
        };
        let room = MAX_COMMAND_BYTES.saturating_sub(command(&total, "").len());
        let piece = TERMINAL_STAGE_CHUNK.min(room / 4 * 3);
        if piece == 0 {
            return Err(Error::InvalidRequest);
        }
        let chunks = bytes.chunks(piece);
        let empty = bytes.is_empty().then_some(bytes);
        for (index, chunk) in chunks.chain(empty).enumerate() {
            let offset = index * piece;
            let encoded = STANDARD.encode(mask_terminal_input(&key, offset, chunk));
            let output = self
                .exec
                .run(
                    &self.target,
                    &command(&offset.to_string(), &encoded),
                    ExecUser::Controller,
                    cutoff,
                )
                .await?;
            if !output.empty_success() {
                return Err(Error::InvalidExecReply);
            }
        }
        Ok(digest)
    }

    async fn terminal_input_key(
        &self,
        directory: &str,
        cutoff: Instant,
    ) -> Result<[u8; KEY_BYTES]> {
        let command = command::python(STAGE_INPUT, &["key", directory], false);
        let output = self
            .exec
            .run(&self.target, &command, ExecUser::Controller, cutoff)
            .await?;
        if output.exit_code != 0 || !output.no_diagnostics() {
            return Err(Error::InvalidExecReply);
        }
        match STANDARD
            .decode(output.stdout)
            .ok()
            .and_then(|key| key.try_into().ok())
        {
            Some(key) => Ok(key),
            None => Err(Error::InvalidExecReply),
        }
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
        let layout = self.layout()?.parameters();
        let size = length.to_string();
        let command = command::python(
            reader::SOURCE,
            &[
                "file",
                layout.staging_root,
                layout.controller,
                &self.id,
                "0",
                &size,
                "0",
                &size,
            ],
            false,
        );
        let output = self
            .exec
            .run(&self.target, &command, ExecUser::Root, cutoff)
            .await?;
        match reader::decode(output, 0, length)? {
            (bytes, reader::PollStatus::Ended) => Ok(bytes),
            _ => Err(Error::InvalidExecReply),
        }
    }
}

fn mask_terminal_input(key: &[u8; KEY_BYTES], mut offset: usize, mut chunk: &[u8]) -> Vec<u8> {
    let stream = Sha256::new().chain_update(key).chain_update(INPUT_DOMAIN);
    let mut masked = Vec::with_capacity(chunk.len());
    while !chunk.is_empty() {
        let block = (offset / KEY_BYTES) as u64;
        let pad = stream.clone().chain_update(block.to_be_bytes()).finalize();
        let within_block = offset % KEY_BYTES;
        let count = (KEY_BYTES - within_block).min(chunk.len());
        let (part, rest) = chunk.split_at(count);
        masked.extend(
            part.iter()
                .zip(&pad[within_block..])
                .map(|(byte, mask)| byte ^ mask),
        );
        offset += count;
        chunk = rest;
    }
    masked
}
