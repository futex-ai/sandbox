//! Caller-owned image preparation without provider resource mutations.

use async_trait::async_trait;
use sandbox_interface::{
    BackendPrepareImageRequest, BackendPreparedImage, Error, Result, RetainedSandboxRef,
    SandboxImagePreparation,
};
use tokio::time::Instant;

use crate::error::Error as AdapterError;

use super::{Agent37SandboxBackend, files, image_phase};

#[async_trait]
impl SandboxImagePreparation for Agent37SandboxBackend {
    async fn prepare_image(
        &self,
        request: BackendPrepareImageRequest,
    ) -> Result<BackendPreparedImage> {
        if !request.owner.is_platform() {
            return Err(Error::PlatformOwnerRequired);
        }
        for input in &request.input_files {
            files::validate(&input.root, &input.path, input.bytes.len())?;
        }
        let source = RetainedSandboxRef {
            sandbox_id: request.sandbox_id,
            provider_ref: request.source_provider_ref,
        };
        let phases = image_phase::requests(
            &source.provider_ref,
            request.setup_script,
            request.verify_commands,
        )?;

        for input in request.input_files {
            let access = self
                .image_access(
                    &source.provider_ref,
                    Instant::now() + files::TRANSFER_BUDGET,
                )
                .await?
                .ok_or_else(|| self.failure(AdapterError::Unavailable))?;
            self.stage_file(access, input.root, input.path, input.bytes)
                .await?;
        }
        for phase in phases {
            phase.run(self, &source).await?;
        }
        let size_bytes = self.scrub_and_measure(&source.provider_ref).await?;
        Ok(BackendPreparedImage {
            source_provider_ref: source.provider_ref,
            size_bytes,
        })
    }
}
