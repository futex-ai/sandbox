//! Reads a trusted transcript through the existing protected file export.

use sandbox_interface::{BackendFileContent, Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, Result};
use sandbox_runtime_assets::trusted_runtime::{exit_codes, manifest::Manifest};
use tokio::time::{Instant, timeout_at};

use crate::trusted_runtime::{
    attempt::Attempt, layout::TERMINAL_STORAGE, staged::read_verified_chunks,
};

use super::TerminalAccess;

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
            Some(exit_codes::NOT_FOUND) if output.stdout.is_empty() => {
                return Err(Error::NotFound {
                    resource: ResourceKind::File,
                });
            }
            Some(exit_codes::NOT_REGULAR) => return Err(Error::FileNotRegular),
            Some(exit_codes::TOO_LARGE) => {
                return Err(Error::FileTooLarge {
                    limit: FILE_TRANSFER_MAX_BYTES,
                });
            }
            _ => return Err(self.unavailable()),
        }
        match read_verified_chunks(attempt, &output.stdout, offset, maximum).await {
            Ok(content) => Ok(content),
            Err(_) => Err(self.unavailable()),
        }
    }
}
