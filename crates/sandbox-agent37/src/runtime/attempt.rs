//! One private, digest-bound attempt and its abandonment lease.

use std::{sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use tokio::{runtime::Handle, time::Instant};
use uuid::Uuid;

use crate::{
    error::{Error, Result},
    runtime_conventions::Agent37RuntimeConventions,
    transport::exec::{ExecClient, ExecTarget, ExecUser, MAX_COMMAND_BYTES},
    trusted_runtime::{
        command as pinned,
        layout::RuntimeLayout,
        manifest::{Bundle, Manifest},
        staged::digest,
    },
};

use super::{bootstrap, command, resize, session::Session};

const UPLOAD_PIECE: usize = 64 * 1024;
const MAX_BUNDLE: usize = 2 * 1024 * 1024;
const UPLOAD: &str = include_str!("helpers/chunk.py");

pub(crate) const CLEANUP_BUDGET: Duration = Duration::from_secs(2);

pub(crate) struct Attempt {
    pub(super) exec: Arc<ExecClient>,
    pub(super) target: Arc<ExecTarget>,
    pub(super) id: String,
    pub(super) digest: String,
    supervisor_layout: Layout,
    armed: bool,
}

struct Layout {
    controller: String,
    home: String,
    stage: String,
    workspace: String,
}

impl Layout {
    fn checked(&self) -> Result<RuntimeLayout<'_>> {
        bootstrap::layout(&self.controller, &self.home, &self.stage, &self.workspace)
    }
}

impl Attempt {
    pub(crate) async fn prepare(
        exec: Arc<ExecClient>,
        target: Arc<ExecTarget>,
        conventions: &Agent37RuntimeConventions,
        workspace: String,
        manifest: Manifest,
        deadline: Instant,
    ) -> Result<Self> {
        Self::prepare_with_release_cutoff(
            exec,
            target,
            conventions,
            workspace,
            manifest,
            deadline,
            None,
        )
        .await
    }

    /// Stages an attempt and applies a sandbox launch cutoff when used for resize.
    pub(crate) async fn prepare_with_release_cutoff(
        exec: Arc<ExecClient>,
        target: Arc<ExecTarget>,
        conventions: &Agent37RuntimeConventions,
        workspace: String,
        manifest: Manifest,
        deadline: Instant,
        release_by: Option<Instant>,
    ) -> Result<Self> {
        let controller = conventions.controller_account().to_owned();
        let workload = conventions.workload_account().to_owned();
        let bootstrap::Controller { home, resize_clock } = bootstrap::controller_with_clock(
            &exec,
            &target,
            &controller,
            deadline,
            release_by.is_some(),
        )
        .await?;
        let resize_cutoff = match release_by {
            Some(release_by) => Some(
                resize_clock
                    .ok_or(Error::InvalidExecReply)?
                    .cutoff(release_by)?,
            ),
            None => None,
        };
        let stage = bootstrap::staging_root(&home);
        let supervisor_layout = Layout {
            controller,
            home,
            stage,
            workspace,
        };
        let layout = supervisor_layout.checked()?;
        let id = Uuid::new_v4().simple().to_string();
        let bundle = Bundle::new(&layout, id.clone(), workload.clone(), manifest);
        let bytes = match resize_cutoff {
            Some(cutoff) => resize::encode_bundle(&bundle, cutoff)?,
            None => match serde_json::to_vec(&bundle) {
                Ok(bytes) => bytes,
                Err(_) => return Err(Error::InvalidRequest),
            },
        };
        if bytes.len() > MAX_BUNDLE {
            return Err(Error::InvalidRequest);
        }
        let digest = digest(&bytes);
        let command = bootstrap::bootstrap(&layout, &workload, &id, target.one_shot);
        let attempt = Self {
            exec,
            target,
            id,
            digest,
            supervisor_layout,
            armed: true,
        };
        let result = attempt.initialize(&command, &bytes, deadline).await;
        if let Err(error) = result {
            attempt.abandon().await;
            return Err(error);
        }
        Ok(attempt)
    }

    async fn initialize(&self, bootstrap: &str, bytes: &[u8], deadline: Instant) -> Result<()> {
        let output = self
            .exec
            .run(&self.target, bootstrap, ExecUser::Root, deadline)
            .await?;
        bootstrap::checked_exit(&output)?;
        if !output.stdout.is_empty() {
            return Err(Error::InvalidExecReply);
        }
        self.upload(bytes, &self.digest, None, deadline).await
    }

    pub(super) fn layout(&self) -> Result<RuntimeLayout<'_>> {
        self.supervisor_layout.checked()
    }

    pub(super) async fn upload(
        &self,
        bytes: &[u8],
        digest: &str,
        index: Option<usize>,
        deadline: Instant,
    ) -> Result<()> {
        let layout = self.layout()?;
        let path = pinned::staged_path(&layout, &self.id, "");
        let stage = path.trim_end_matches('/');
        let total = bytes.len().to_string();
        let index = index.map(|value| value.to_string());
        let command = |offset: &str, data: &str| {
            let args = [
                stage,
                offset,
                &total,
                digest,
                data,
                index.as_deref().unwrap_or(""),
            ];
            let count = 5 + usize::from(index.is_some());
            command::python(UPLOAD, &args[..count], false)
        };
        let overhead = command(&total, "").len();
        let room = MAX_COMMAND_BYTES.saturating_sub(overhead);
        let piece = UPLOAD_PIECE.min(room / 4 * 3);
        if piece == 0 {
            return Err(Error::InvalidRequest);
        }
        for (part, chunk) in bytes.chunks(piece).enumerate() {
            let encoded = STANDARD.encode(chunk);
            let offset = (part * piece).to_string();
            let output = self
                .exec
                .run(
                    &self.target,
                    &command(&offset, &encoded),
                    ExecUser::Controller,
                    deadline,
                )
                .await?;
            if !output.empty_success() {
                return Err(Error::InvalidExecReply);
            }
        }
        Ok(())
    }

    pub(crate) fn session(&self) -> Result<Session> {
        let layout = self.supervisor_layout.checked()?;
        Ok(Session::new(self, &layout))
    }

    pub(crate) fn delegate_cleanup(&mut self) {
        self.armed = false;
    }

    pub(crate) async fn abandon(mut self) {
        let _ = self.try_abandon().await;
    }

    /// Attempts to remove private staging and confirms the helper completed.
    pub(crate) async fn try_abandon(&mut self) -> Result<()> {
        self.armed = false;
        let command = pinned::abandon(&self.layout()?, &self.id);
        let output = self
            .exec
            .run(
                &self.target,
                &command,
                ExecUser::Root,
                Instant::now() + CLEANUP_BUDGET,
            )
            .await?;
        if output.empty_success() {
            Ok(())
        } else {
            Err(Error::InvalidExecReply)
        }
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let (Ok(layout), Ok(runtime)) = (self.supervisor_layout.checked(), Handle::try_current())
        {
            let command = pinned::abandon(&layout, &self.id);
            let exec = self.exec.clone();
            let target = self.target.clone();
            let _cleanup = runtime.spawn(async move {
                let _ = exec
                    .run(
                        &target,
                        &command,
                        ExecUser::Root,
                        Instant::now() + CLEANUP_BUDGET,
                    )
                    .await;
            });
        }
    }
}
