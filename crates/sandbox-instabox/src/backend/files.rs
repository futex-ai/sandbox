//! Trusted regular-file reads and replacement on the InstaBox backend.

use async_trait::async_trait;
use sandbox_interface::{
    BackendFileContent, BackendReadFileRequest, BackendWriteFileRequest, Result, SandboxFiles,
};

use crate::files::{read, write};

use super::configured::InstaboxSandboxBackend;

#[async_trait]
impl SandboxFiles for InstaboxSandboxBackend {
    async fn read_file(&self, request: BackendReadFileRequest) -> Result<BackendFileContent> {
        read::read(self, request).await
    }

    async fn write_file(&self, request: BackendWriteFileRequest) -> Result<()> {
        write::write(self, request).await
    }
}
