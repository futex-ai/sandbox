//! Confined ranged reads and verified replacement through the Agent37 exec transport.

use std::time::Duration;

use async_trait::async_trait;
use sandbox_interface::{
    BackendFileContent, BackendReadFileRequest, BackendWriteFileRequest, Error,
    FILE_TRANSFER_MAX_BYTES, FILE_TRANSFER_PATH_MAX_BYTES, ProviderRef, ResourceKind, Result,
    SandboxFiles,
};
use tokio::time::Instant;

use crate::{
    error::{Error as AdapterError, Result as AdapterResult},
    runtime::{Attempt, FileAttempt, WriteOutcome},
    trusted_runtime::{exit_codes, manifest::Manifest, staged::StagedPayload},
};

use super::{Agent37SandboxBackend, access::Access};

pub(super) const TRANSFER_BUDGET: Duration = Duration::from_secs(30 * 60);

#[async_trait]
impl SandboxFiles for Agent37SandboxBackend {
    async fn read_file(&self, request: BackendReadFileRequest) -> Result<BackendFileContent> {
        validate(&request.root, &request.path, request.max_bytes)?;
        let BackendReadFileRequest {
            sandbox_provider_ref,
            root,
            path,
            offset,
            max_bytes,
        } = request;
        let manifest = Manifest::Read {
            root,
            path,
            offset,
            max_bytes,
        };
        let access = self.file_access(&sandbox_provider_ref).await?;
        let (attempt, deadline) = self.file_attempt(access, manifest).await?;
        let result = self
            .read_export(&attempt, offset, max_bytes, deadline)
            .await;
        attempt.clean().await;
        result
    }

    async fn write_file(&self, request: BackendWriteFileRequest) -> Result<()> {
        validate(&request.root, &request.path, request.bytes.len())?;
        let access = self.file_access(&request.sandbox_provider_ref).await?;
        self.stage_file(access, request.root, request.path, request.bytes)
            .await
    }
}

impl Agent37SandboxBackend {
    pub(super) async fn stage_file(
        &self,
        access: Access,
        root: String,
        path: String,
        bytes: Vec<u8>,
    ) -> Result<()> {
        let manifest = Manifest::Write {
            root,
            path,
            payload: StagedPayload::new(&bytes),
            retain_fence: true,
        };
        let (mut attempt, deadline) = self.file_attempt(access, manifest).await?;
        let result = match attempt.upload(&bytes, deadline).await {
            Ok(()) => match attempt.replace(deadline).await {
                Ok(WriteOutcome::Committed) => Ok(()),
                Ok(WriteOutcome::Rejected(code)) => Err(self.file_status(code)),
                Ok(WriteOutcome::Revoked) => Err(self.file_unavailable()),
                Ok(WriteOutcome::Unconfirmed) => Err(Error::FileWriteUnconfirmed),
                Err(error) => self.file_result(Err(error)),
            },
            Err(error) => self.file_result(Err(error)),
        };
        attempt.clean().await;
        result
    }

    async fn file_access(&self, reference: &ProviderRef) -> Result<Access> {
        self.runtime_access(reference, Instant::now() + TRANSFER_BUDGET, false)
            .await?
            .ok_or_else(|| self.file_unavailable())
    }

    async fn file_attempt(
        &self,
        access: Access,
        manifest: Manifest,
    ) -> Result<(FileAttempt, Instant)> {
        let permit = access.target.reserve_supervisor(access.deadline).await;
        let permit = self.file_result(permit)?;
        let conventions = self.config.runtime_conventions();
        let attempt = Attempt::prepare(
            self.exec.clone(),
            access.target,
            conventions,
            access.workspace,
            manifest,
            access.deadline,
        )
        .await;
        Ok((
            FileAttempt::new(
                self.file_result(attempt)?,
                conventions.workload_account(),
                permit,
            ),
            access.deadline,
        ))
    }

    async fn read_export(
        &self,
        attempt: &FileAttempt,
        offset: u64,
        maximum: usize,
        deadline: Instant,
    ) -> Result<BackendFileContent> {
        let reply = self.file_result(attempt.export(deadline).await)?;
        if reply.code != 0 {
            return Err(self.file_status(reply.code));
        }
        self.file_result(
            attempt
                .download_export(&reply.output, offset, maximum, deadline)
                .await,
        )
    }

    fn file_status(&self, code: i32) -> Error {
        match code {
            exit_codes::NOT_FOUND => Error::NotFound {
                resource: ResourceKind::File,
            },
            exit_codes::INVALID_ROOT => Error::InvalidFilePath { field: "root" },
            exit_codes::NOT_REGULAR => Error::FileNotRegular,
            exit_codes::TOO_LARGE => Error::FileTooLarge {
                limit: FILE_TRANSFER_MAX_BYTES,
            },
            exit_codes::INVALID_PATH => Error::InvalidFilePath { field: "path" },
            _ => self.file_unavailable(),
        }
    }

    fn file_result<T>(&self, result: AdapterResult<T>) -> Result<T> {
        match result {
            Err(
                AdapterError::DeadlineExpired
                | AdapterError::ExecAmbiguous
                | AdapterError::InvalidExecReply
                | AdapterError::TruncatedExecReply,
            ) => Err(self.file_unavailable()),
            result => self.result(result),
        }
    }

    fn file_unavailable(&self) -> Error {
        self.failure(AdapterError::Unavailable)
    }
}

pub(super) fn validate(root: &str, path: &str, size: usize) -> Result<()> {
    for (field, value) in [("root", root), ("path", path)] {
        if value.len() > FILE_TRANSFER_PATH_MAX_BYTES {
            return Err(Error::TextTooLarge {
                field,
                limit: FILE_TRANSFER_PATH_MAX_BYTES,
            });
        }
    }
    let valid = |value: &str| {
        !value.contains('\0')
            && value
                .split('/')
                .all(|part| !matches!(part, "" | "." | ".."))
    };
    if root != "/" && !root.strip_prefix('/').is_some_and(valid) {
        return Err(Error::InvalidFilePath { field: "root" });
    }
    if !valid(path) {
        return Err(Error::InvalidFilePath { field: "path" });
    }
    if size > FILE_TRANSFER_MAX_BYTES {
        return Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        });
    }
    Ok(())
}
