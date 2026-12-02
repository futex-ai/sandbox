//! Private file steps, bounded cleanup, and a cancellation guard for replacement.

use std::{sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use tokio::{runtime::Handle, sync::OwnedSemaphorePermit, time::Instant};

use crate::{
    error::{Error, Result},
    transport::exec::ExecUser,
    trusted_runtime::{
        exit_codes,
        staged::{CHUNK_BYTES, digest},
    },
};

use super::{Attempt, command, reader};

const ACTION: &str = concat!(
    include_str!("helpers/spool.py"),
    include_str!("helpers/file_action.py")
);
const LOADER: &str = include_str!("../trusted_runtime/helpers/loader.py");
const ACTION_BUDGET: Duration = Duration::from_secs(120);
const CLEANUP_BUDGET: Duration = Duration::from_secs(25);
pub(crate) const DOWNLOAD_PIECE: usize = 256 * 1024;

pub(crate) struct FileAttempt {
    commands: Arc<FileCommands>,
    cleanup: Option<Cleanup>,
}

struct FileCommands {
    attempt: Attempt,
    workload: String,
    _permit: OwnedSemaphorePermit,
}

#[derive(Clone, Copy)]
enum Cleanup {
    Staging,
    Writer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileStep {
    Read,
    Assemble,
    Write,
    Reconcile,
    Clean,
}

impl FileStep {
    fn action(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Assemble => "assemble",
            Self::Write => "write",
            Self::Reconcile => "reconcile",
            Self::Clean => "clean",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileReply {
    attempt: String,
    action: String,
    pub(crate) code: i32,
    pub(crate) output: String,
}

pub(crate) enum WriteOutcome {
    Committed,
    Rejected(i32),
    Revoked,
    Unconfirmed,
}

impl FileAttempt {
    pub(crate) fn new(mut attempt: Attempt, workload: &str, permit: OwnedSemaphorePermit) -> Self {
        attempt.delegate_cleanup();
        Self {
            commands: Arc::new(FileCommands {
                attempt,
                workload: workload.to_owned(),
                _permit: permit,
            }),
            cleanup: Some(Cleanup::Staging),
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.commands.attempt.id
    }

    pub(crate) async fn upload(&self, bytes: &[u8], deadline: Instant) -> Result<()> {
        for (index, chunk) in bytes.chunks(CHUNK_BYTES).enumerate() {
            self.commands
                .attempt
                .upload(chunk, &digest(chunk), Some(index), deadline)
                .await?;
        }
        let output = self.commands.run(FileStep::Assemble, deadline).await?;
        if output.code != 0 {
            return Err(Error::InvalidExecReply);
        }
        Ok(())
    }

    pub(crate) async fn export(&self, deadline: Instant) -> Result<FileReply> {
        self.commands.run(FileStep::Read, deadline).await
    }

    pub(crate) async fn download(
        &self,
        index: usize,
        size: usize,
        offset: usize,
        length: usize,
        deadline: Instant,
    ) -> Result<Vec<u8>> {
        let attempt = &self.commands.attempt;
        let layout = attempt.layout()?.parameters();
        let command = command::python(
            reader::SOURCE,
            &[
                "file",
                layout.staging_root,
                layout.controller,
                &attempt.id,
                &index.to_string(),
                &size.to_string(),
                &offset.to_string(),
                &length.to_string(),
            ],
            false,
        );
        let reply = attempt
            .exec
            .run(&attempt.target, &command, ExecUser::Root, deadline)
            .await?;
        match reader::decode(reply, offset as u64, length)? {
            (bytes, reader::PollStatus::Ended) => Ok(bytes),
            _ => Err(Error::InvalidExecReply),
        }
    }

    pub(crate) async fn replace(&mut self, deadline: Instant) -> WriteOutcome {
        self.cleanup = Some(Cleanup::Writer);
        let outcome = match self.commands.run(FileStep::Write, deadline).await {
            Ok(FileReply { code: 0, .. }) => WriteOutcome::Committed,
            Ok(FileReply { code, .. }) if definitive_rejection(code) => {
                WriteOutcome::Rejected(code)
            }
            _ => self.commands.reconcile().await,
        };
        self.cleanup = match outcome {
            WriteOutcome::Unconfirmed => None,
            _ => Some(Cleanup::Staging),
        };
        outcome
    }

    pub(crate) async fn clean(mut self) {
        if self.cleanup.is_some() {
            self.commands.clean().await;
            self.cleanup = None;
        }
    }
}

impl FileCommands {
    async fn run(&self, step: FileStep, deadline: Instant) -> Result<FileReply> {
        let attempt = &self.attempt;
        let layout = attempt.layout()?.parameters();
        let budget = deadline
            .saturating_duration_since(Instant::now())
            .min(ACTION_BUDGET)
            .as_millis()
            .to_string();
        let command = command::python(
            ACTION,
            &[
                layout.staging_root,
                layout.state_root,
                layout.controller,
                &self.workload,
                &attempt.id,
                &attempt.digest,
                step.action(),
                &budget,
                &STANDARD.encode(LOADER),
            ],
            false,
        );
        let command = format!("/usr/bin/sudo -n {command}");
        let output = attempt
            .exec
            .run(&attempt.target, &command, ExecUser::Root, deadline)
            .await?;
        if output.exit_code != 0 || !output.no_diagnostics() {
            return Err(Error::InvalidExecReply);
        }
        match serde_json::from_str::<FileReply>(&output.stdout) {
            Ok(reply)
                if reply.attempt == attempt.id
                    && reply.action == step.action()
                    && (step == FileStep::Read || reply.output.is_empty()) =>
            {
                Ok(reply)
            }
            _ => Err(Error::InvalidExecReply),
        }
    }

    async fn reconcile(&self) -> WriteOutcome {
        let deadline = Instant::now() + CLEANUP_BUDGET;
        match self.run(FileStep::Reconcile, deadline).await {
            Ok(FileReply { code: 0, .. }) => WriteOutcome::Revoked,
            Ok(FileReply {
                code: exit_codes::WRITE_COMMITTED,
                ..
            }) => WriteOutcome::Committed,
            _ => WriteOutcome::Unconfirmed,
        }
    }

    async fn clean(&self) {
        let _ = self
            .run(FileStep::Clean, Instant::now() + CLEANUP_BUDGET)
            .await;
    }
}

impl Drop for FileAttempt {
    fn drop(&mut self) {
        if let (Some(cleanup), Ok(runtime)) = (self.cleanup, Handle::try_current()) {
            let commands = self.commands.clone();
            let _cleanup = runtime.spawn(async move {
                if matches!(cleanup, Cleanup::Writer)
                    && matches!(commands.reconcile().await, WriteOutcome::Unconfirmed)
                {
                    return;
                }
                commands.clean().await;
            });
        }
    }
}

fn definitive_rejection(code: i32) -> bool {
    matches!(
        code,
        exit_codes::INVALID_ROOT
            | exit_codes::NOT_REGULAR
            | exit_codes::TOO_LARGE
            | exit_codes::INVALID_PATH
            | exit_codes::STAGED_PAYLOAD_INVALID
    )
}
