//! Trusted PTY support on the InstaBox backend.

use async_trait::async_trait;
use sandbox_interface::{
    BackendInputRequest, BackendOutputRequest, BackendTerminal, BackendTerminalCreateRequest,
    BackendTerminalOutput, ProviderRef, Result, SandboxTerminals,
};

use crate::terminal::{create, input, operations, output};

use super::configured::InstaboxSandboxBackend;

#[async_trait]
impl SandboxTerminals for InstaboxSandboxBackend {
    async fn create_terminal(
        &self,
        request: BackendTerminalCreateRequest,
    ) -> Result<BackendTerminal> {
        create::create(self, request, self.terminal_tag_prefix()).await
    }

    async fn recover_terminal_create(
        &self,
        request: BackendTerminalCreateRequest,
    ) -> Result<Option<BackendTerminal>> {
        create::recover(self, request, self.terminal_tag_prefix()).await
    }

    async fn inspect_terminal(
        &self,
        sandbox: ProviderRef,
        terminal: ProviderRef,
    ) -> Result<BackendTerminal> {
        operations::inspect(self, sandbox, terminal, self.terminal_tag_prefix()).await
    }

    async fn read_terminal(&self, request: BackendOutputRequest) -> Result<BackendTerminalOutput> {
        output::read(self, request, self.terminal_tag_prefix()).await
    }

    async fn write_terminal(&self, request: BackendInputRequest) -> Result<()> {
        input::write(self, request, self.terminal_tag_prefix()).await
    }

    async fn close_terminal(&self, sandbox: ProviderRef, terminal: ProviderRef) -> Result<()> {
        operations::close(self, sandbox, terminal, self.terminal_tag_prefix()).await
    }

    async fn clean_restored_terminals(&self, sandbox: ProviderRef) -> Result<()> {
        operations::clean_restored(self, sandbox, self.terminal_tag_prefix()).await
    }
}

impl InstaboxSandboxBackend {
    fn terminal_tag_prefix(&self) -> &str {
        self.config.runtime_conventions().terminal_tag_prefix()
    }
}
