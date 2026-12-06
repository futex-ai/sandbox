//! Image preparation on a caller-owned InstaBox source.

use async_trait::async_trait;
use sandbox_interface::{
    BackendPrepareImageRequest, BackendPreparedImage, BackendWriteFileRequest, Error, ProviderRef,
    Result, RetainedSandboxRef, SandboxFiles, SandboxId, SandboxImagePreparation,
};

use super::{configured::InstaboxSandboxBackend, image_phase, image_scrub, image_source};

#[async_trait]
impl SandboxImagePreparation for InstaboxSandboxBackend {
    async fn prepare_image(
        &self,
        request: BackendPrepareImageRequest,
    ) -> Result<BackendPreparedImage> {
        if !request.owner.is_platform() {
            return Err(Error::PlatformOwnerRequired);
        }
        let sandbox_id = request.sandbox_id;
        let source_provider_ref = request.source_provider_ref.clone();
        match prepare_source(self, request).await {
            Ok(size_bytes) => Ok(BackendPreparedImage {
                source_provider_ref,
                size_bytes,
            }),
            Err(error) => Err(with_retained_source(error, sandbox_id, source_provider_ref)),
        }
    }
}

async fn prepare_source(
    backend: &InstaboxSandboxBackend,
    request: BackendPrepareImageRequest,
) -> Result<u64> {
    let BackendPrepareImageRequest {
        source_provider_ref,
        input_files,
        setup_script,
        verify_commands,
        ..
    } = request;
    for input in &input_files {
        image_source::validate_file(input)?;
    }
    let phases =
        image_phase::validated_requests(&source_provider_ref, setup_script, verify_commands)?;
    image_source::require_capture_lifetime(backend, &source_provider_ref).await?;

    for input in input_files {
        backend
            .write_file(BackendWriteFileRequest {
                sandbox_provider_ref: source_provider_ref.clone(),
                root: input.root,
                path: input.path,
                bytes: input.bytes,
            })
            .await?;
    }
    for phase in phases {
        image_phase::run(backend, phase).await?;
    }
    image_scrub::scrub_and_measure(backend, &source_provider_ref).await
}

fn with_retained_source(error: Error, sandbox_id: SandboxId, provider_ref: ProviderRef) -> Error {
    let retained_sandbox = Some(RetainedSandboxRef {
        sandbox_id,
        provider_ref,
    });
    match error {
        Error::ImageSetupFailed { command, .. } => Error::ImageSetupFailed {
            command,
            retained_sandbox,
        },
        Error::ImageVerificationFailed { index, command, .. } => Error::ImageVerificationFailed {
            index,
            command,
            retained_sandbox,
        },
        error => error,
    }
}
