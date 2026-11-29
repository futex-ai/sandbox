//! Reads a trusted transcript through the existing protected file export.

use sandbox_interface::{BackendFileContent, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, Result};
use tokio::time::{Instant, timeout_at};

use crate::{
    runtime::client::decode,
    trusted_runtime::{
        attempt::Attempt,
        manifest::{Manifest, ReadResult, digest},
    },
};

use super::{TERMINAL_STORAGE, TerminalAccess};

const CHUNK_BYTES: usize = 4 * 1024 * 1024;

impl TerminalAccess {
    /// Exports ranges through protected chunks, with their original size and digest.
    pub(crate) async fn read_transcript(
        &self,
        name: String,
        offset: u64,
        maximum: usize,
        completion: Instant,
    ) -> Result<BackendFileContent> {
        let cutoff = self.execution_cutoff(completion)?;
        let attempt = self
            .prepare(
                Manifest::Read {
                    root: TERMINAL_STORAGE.to_owned(),
                    path: name,
                    offset,
                    max_bytes: maximum,
                },
                cutoff,
            )
            .await?;
        let mut staging = attempt.abandon_on_drop();
        let result = timeout_at(cutoff, self.read_chunks(&attempt, offset, maximum)).await;
        self.clean(&attempt, &mut staging, completion).await;
        match result {
            Ok(output) => output,
            Err(_) => Err(self.unavailable()),
        }
    }

    async fn read_chunks(
        &self,
        attempt: &Attempt,
        offset: u64,
        maximum: usize,
    ) -> Result<BackendFileContent> {
        let output = match attempt.run("read").await {
            Ok(output) if output.normal => output,
            Ok(_) => return Err(self.unavailable()),
            Err(error) => return Err(self.step_error(error)),
        };
        match output.exit_code {
            Some(0) => {}
            Some(44) if output.stdout.is_empty() => {
                return Err(Error::NotFound {
                    resource: ResourceKind::File,
                });
            }
            Some(46) => return Err(Error::FileNotRegular),
            Some(47) => {
                return Err(Error::FileTooLarge {
                    limit: FILE_TRANSFER_MAX_BYTES,
                });
            }
            _ => return Err(self.unavailable()),
        }
        let result: ReadResult = match decode(output.stdout.as_bytes()) {
            Ok(result) => result,
            Err(_) => return Err(self.unavailable()),
        };
        let selected = result.total_size.saturating_sub(offset).min(maximum as u64) as usize;
        if result.version != 1
            || result.attempt != attempt.id
            || result.total_size > FILE_TRANSFER_MAX_BYTES as u64
            || result.sizes.len() != selected.div_ceil(CHUNK_BYTES)
        {
            return Err(self.unavailable());
        }
        let mut bytes = Vec::with_capacity(selected);
        for (index, length) in result.sizes.into_iter().enumerate() {
            if length != (selected - bytes.len()).min(CHUNK_BYTES) {
                return Err(self.unavailable());
            }
            let remaining = match attempt.remaining() {
                Ok(remaining) => remaining,
                Err(_) => return Err(self.unavailable()),
            };
            let chunk = match attempt
                .api
                .download(
                    &attempt.sandbox,
                    attempt.path(&format!("chunk-{index}")),
                    remaining,
                )
                .await
            {
                Ok(chunk) if chunk.len() == length => chunk,
                _ => return Err(self.unavailable()),
            };
            bytes.extend(chunk);
        }
        if bytes.len() != selected || digest(&bytes) != result.digest {
            return Err(self.unavailable());
        }
        Ok(BackendFileContent {
            bytes,
            total_size: result.total_size,
        })
    }
}
