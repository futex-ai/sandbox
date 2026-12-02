//! Verify staged file and transcript exports over bounded exec slices.

use sandbox_interface::BackendFileContent;
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::ExecUser,
    trusted_runtime::staged::ReadResult,
};

use super::{Attempt, command, reader};

/// Maximum decoded bytes in one staged export reply.
pub(crate) const DOWNLOAD_PIECE: usize = 256 * 1024;

impl Attempt {
    /// Returns only the range that matches the pinned export header and digest.
    pub(crate) async fn download_export(
        &self,
        header: &str,
        offset: u64,
        maximum: usize,
        deadline: Instant,
    ) -> Result<BackendFileContent> {
        if !header.trim_start().starts_with('{') {
            return Err(Error::InvalidExecReply);
        }
        let Ok(export) = ReadResult::decode(header.as_bytes(), &self.id, offset, maximum) else {
            return Err(Error::InvalidExecReply);
        };
        let mut bytes = Vec::with_capacity(export.selected_bytes());
        for (index, length) in export.chunk_lengths().enumerate() {
            let Ok(length) = length else {
                return Err(Error::InvalidExecReply);
            };
            for offset in (0..length).step_by(DOWNLOAD_PIECE) {
                let piece = (length - offset).min(DOWNLOAD_PIECE);
                let chunk = self
                    .download_piece(index, length, offset, piece, deadline)
                    .await?;
                if ReadResult::append_chunk(&mut bytes, chunk, piece).is_err() {
                    return Err(Error::InvalidExecReply);
                }
            }
        }
        export.finish(bytes).ok().ok_or(Error::InvalidExecReply)
    }

    async fn download_piece(
        &self,
        index: usize,
        size: usize,
        offset: usize,
        length: usize,
        deadline: Instant,
    ) -> Result<Vec<u8>> {
        let layout = self.layout()?.parameters();
        let command = command::python(
            reader::SOURCE,
            &[
                "file",
                layout.staging_root,
                layout.controller,
                &self.id,
                &index.to_string(),
                &size.to_string(),
                &offset.to_string(),
                &length.to_string(),
            ],
            false,
        );
        let output = self
            .exec
            .run(&self.target, &command, ExecUser::Root, deadline)
            .await?;
        match reader::decode(output, offset as u64, length)? {
            (bytes, reader::PollStatus::Ended) => Ok(bytes),
            _ => Err(Error::InvalidExecReply),
        }
    }
}
