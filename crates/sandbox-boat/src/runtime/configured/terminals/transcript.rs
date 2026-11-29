//! Reads a trusted transcript through the existing protected file export.

use sandbox_interface::{BackendFileContent, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, Result};
use tokio::time::{Instant, timeout_at};

use crate::{
    runtime::client::decode,
    trusted_runtime::{
        attempt::Attempt,
        manifest::Manifest,
        staged::{ReadResult, read_verified_chunks},
    },
};

use super::{TERMINAL_STORAGE, TerminalAccess};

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
        match read_verified_chunks(attempt, result, offset, maximum).await {
            Ok(content) => Ok(content),
            Err(_) => Err(self.unavailable()),
        }
    }
}
