//! Detached execution and bounded, explicitly offset-addressed event reads.

use std::sync::Arc;

use tokio::{sync::OwnedSemaphorePermit, time::Instant};

use crate::{
    error::{Error, Result},
    transport::{
        dispatch::ExecDispatch,
        exec::{ExecClient, ExecTarget, ExecUser},
    },
    trusted_runtime::{command as pinned, layout::RuntimeLayout},
};

use super::{
    attempt::{Attempt, CLEANUP_BUDGET},
    bootstrap::STATE,
    command,
    reader::{self, PollStatus},
};

const SUPERVISOR: &str = concat!(
    include_str!("helpers/spool.py"),
    include_str!("helpers/supervisor.py")
);
const POLL_MAX: usize = 64 * 1024;

pub(crate) struct Session {
    exec: Arc<ExecClient>,
    target: Arc<ExecTarget>,
    pub(crate) id: String,
    launch: String,
    launch_dispatch: ExecDispatch,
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

impl Session {
    pub(super) fn new(attempt: &Attempt, layout: &RuntimeLayout<'_>) -> Self {
        let loader = |action| pinned::loader(layout, &attempt.id, &attempt.digest, action, None);
        Self {
            exec: attempt.exec.clone(),
            target: attempt.target.clone(),
            id: attempt.id.clone(),
            launch: loader("supervise"),
            launch_dispatch: ExecDispatch::default(),
            release: loader("release"),
            ack: loader("ack"),
            terminate: loader("terminate"),
            abandon: pinned::abandon(layout, &attempt.id),
        }
    }

    pub(crate) async fn reserve(&self, deadline: Instant) -> Result<OwnedSemaphorePermit> {
        self.target.reserve_supervisor(deadline).await
    }

    pub(crate) async fn start(&self, deadline: Instant, resize: bool) -> Result<()> {
        let milliseconds = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .to_string();
        let one_shot = self
            .target
            .one_shot
            .map_or_else(String::new, |time| time.to_string());
        let terminate = if resize { "" } else { &self.terminate };
        let launch = command::python(
            SUPERVISOR,
            &[
                STATE,
                &self.id,
                &milliseconds,
                &one_shot,
                &self.launch,
                terminate,
                &self.abandon,
            ],
            false,
        );
        self.exec
            .start(&self.target, &launch, deadline, Some(&self.launch_dispatch))
            .await
    }

    /// A refused cleanup can leave a supervisor that started or may have started.
    pub(crate) fn supervisor_may_remain_after_refusal(&self) -> bool {
        self.launch_dispatch.may_have_sent() && self.target.wake_refused()
    }

    pub(crate) async fn poll(&self, offset: u64, deadline: Instant) -> Result<Poll> {
        let command = command::python(
            reader::SOURCE,
            &[STATE, &self.id, &offset.to_string()],
            false,
        );
        let output = self
            .exec
            .run(&self.target, &command, ExecUser::Root, deadline)
            .await?;
        let received = Instant::now();
        let (data, status) = reader::decode(output, offset, POLL_MAX)?;
        Ok(Poll {
            data,
            status,
            received,
        })
    }

    pub(crate) async fn release(
        &self,
        deadline: Instant,
        dispatch: Option<&ExecDispatch>,
    ) -> Result<()> {
        let Some(dispatch) = dispatch else {
            return self.empty(&self.release, deadline).await;
        };
        match self
            .exec
            .run_tracked(&self.target, &self.release, deadline, dispatch)
            .await
        {
            Ok(output) if output.empty_success() => Ok(()),
            Ok(_) => Err(Error::InvalidExecReply),
            Err(Error::DeadlineExpired) if dispatch.may_have_sent() => Err(Error::ExecAmbiguous),
            Err(error) => Err(error),
        }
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
