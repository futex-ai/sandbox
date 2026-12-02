//! Detached execution and bounded, explicitly offset-addressed event reads.

use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use tokio::{sync::OwnedSemaphorePermit, time::Instant};

use crate::{
    error::{Error, Result},
    transport::exec::{ExecClient, ExecTarget, ExecUser},
    trusted_runtime::{command as pinned, layout::RuntimeLayout},
};

use super::{
    attempt::{Attempt, CLEANUP_BUDGET},
    bootstrap::STATE,
    command,
};

const SUPERVISOR: &str = concat!(
    include_str!("helpers/spool.py"),
    include_str!("helpers/supervisor.py")
);
const READER: &str = concat!(
    include_str!("helpers/spool.py"),
    include_str!("helpers/reader.py")
);
const POLL_MAX: usize = 64 * 1024;

pub(crate) struct Session {
    exec: Arc<ExecClient>,
    target: Arc<ExecTarget>,
    pub(crate) id: String,
    launch: String,
    release: String,
    ack: String,
    terminate: String,
    abandon: String,
}

pub(crate) struct Poll {
    pub(crate) data: Vec<u8>,
    pub(crate) status: PollStatus,
    pub(crate) received: Instant,
}

#[derive(Deserialize, Clone, Copy, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PollStatus {
    Running,
    Ended,
    Failed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PollReply {
    offset: u64,
    data: String,
    status: PollStatus,
}

impl Session {
    pub(super) fn new(attempt: &Attempt, layout: &RuntimeLayout<'_>) -> Self {
        let loader = |action| pinned::loader(layout, &attempt.id, &attempt.digest, action, None);
        Self {
            exec: attempt.exec.clone(),
            target: attempt.target.clone(),
            id: attempt.id.clone(),
            launch: loader("supervise"),
            release: loader("release"),
            ack: loader("ack"),
            terminate: loader("terminate"),
            abandon: pinned::abandon(layout, &attempt.id),
        }
    }

    pub(crate) async fn reserve(&self, deadline: Instant) -> Result<OwnedSemaphorePermit> {
        self.target.reserve_supervisor(deadline).await
    }

    pub(crate) async fn start(&self, deadline: Instant) -> Result<()> {
        let milliseconds = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .to_string();
        let one_shot = self
            .target
            .one_shot
            .map_or_else(String::new, |time| time.to_string());
        let launch = command::python(
            SUPERVISOR,
            &[
                STATE,
                &self.id,
                &milliseconds,
                &one_shot,
                &self.launch,
                &self.terminate,
                &self.abandon,
            ],
            false,
        );
        self.exec.start(&self.target, &launch, deadline).await
    }

    pub(crate) async fn poll(&self, offset: u64, deadline: Instant) -> Result<Poll> {
        let command = command::python(READER, &[STATE, &self.id, &offset.to_string()], false);
        let output = self
            .exec
            .run(&self.target, &command, ExecUser::Root, deadline)
            .await?;
        let received = Instant::now();
        if output.exit_code != 0 || !output.no_diagnostics() {
            return Err(Error::InvalidExecReply);
        }
        let Ok(reply) = serde_json::from_str::<PollReply>(&output.stdout) else {
            return Err(Error::InvalidExecReply);
        };
        if reply.offset != offset || reply.data.len() > POLL_MAX.div_ceil(3) * 4 {
            return Err(Error::InvalidExecReply);
        }
        let data = match STANDARD.decode(reply.data) {
            Ok(data) if data.len() <= POLL_MAX => data,
            _ => return Err(Error::InvalidExecReply),
        };
        Ok(Poll {
            data,
            status: reply.status,
            received,
        })
    }

    pub(crate) async fn release(&self, deadline: Instant) -> Result<()> {
        self.empty(&self.release, deadline).await
    }

    pub(crate) async fn acknowledge(&self, deadline: Instant) -> Result<()> {
        self.empty(&self.ack, deadline).await
    }

    pub(crate) async fn terminate(&self) -> Result<()> {
        self.empty(&self.terminate, Instant::now() + CLEANUP_BUDGET)
            .await
    }

    pub(crate) async fn acknowledge_cleanup(&self) -> Result<()> {
        self.acknowledge(Instant::now() + CLEANUP_BUDGET).await
    }

    async fn empty(&self, command: &str, deadline: Instant) -> Result<()> {
        let output = self
            .exec
            .run(&self.target, command, ExecUser::Root, deadline)
            .await?;
        if output.empty_success() {
            Ok(())
        } else {
            Err(Error::InvalidExecReply)
        }
    }
}
