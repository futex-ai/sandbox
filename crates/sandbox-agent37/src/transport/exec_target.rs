//! The runtime call's exec route, deadlines, and wake refusal state.

use std::sync::{Arc, Mutex, MutexGuard};

use tokio::{
    sync::OwnedSemaphorePermit,
    time::{Instant, timeout_at},
};

use crate::{
    backend::{
        Agent37Clock,
        mapping::{InstanceState, RuntimeStateCheck},
    },
    control::{ControlApi, InstanceStatus},
    error::{Error, Result},
};

use super::{InstanceId, exec_limits::InstanceLimits};

/// A checked runtime route shared by all execs of one call.
pub(crate) struct ExecTarget {
    pub(super) id: InstanceId,
    pub(super) limits: Arc<InstanceLimits>,
    clock: Arc<dyn Agent37Clock>,
    /// Original one-shot deadline in Unix seconds.
    pub(crate) one_shot: Option<u64>,
    pub(super) allow_wake: bool,
    state_check: RuntimeStateCheck,
    refusal: Mutex<Option<WakeRefusal>>,
}

#[derive(Default)]
struct WakeRefusal {
    state: Option<InstanceState>,
}

impl ExecTarget {
    pub(super) fn new(
        id: InstanceId,
        limits: Arc<InstanceLimits>,
        clock: Arc<dyn Agent37Clock>,
        one_shot: Option<u64>,
        allow_wake: bool,
        state_check: RuntimeStateCheck,
    ) -> Self {
        Self {
            id,
            limits,
            clock,
            one_shot,
            allow_wake,
            state_check,
            refusal: Mutex::default(),
        }
    }

    pub(super) fn check(&self, deadline: Instant) -> Result<()> {
        if self
            .one_shot
            .is_some_and(|end| self.clock.unix_seconds() >= end)
        {
            return Err(Error::OneShotExpired);
        }
        if Instant::now() >= deadline {
            return Err(Error::DeadlineExpired);
        }
        Ok(())
    }

    /// Reads and classifies the exact instance without executing a command.
    pub(super) async fn read_state(
        &self,
        control: &dyn ControlApi,
        cutoff: Instant,
    ) -> Result<(InstanceState, InstanceStatus)> {
        if Instant::now() >= cutoff {
            return Err(Error::DeadlineExpired);
        }
        let Ok(row) = timeout_at(cutoff, control.inspect(&self.id)).await else {
            return Err(Error::DeadlineExpired);
        };
        let row = row?;
        let (state, _) = self.state_check.classify(&row, self.clock.as_ref())?;
        Ok((state, row.status))
    }

    /// Reports whether later sends need their own running-state check.
    pub(crate) fn wake_refused(&self) -> bool {
        self.refusal.lock().map_or(true, |entry| entry.is_some())
    }

    /// Records the refusal even if the control read is canceled.
    pub(super) async fn confirm_running(
        &self,
        control: &dyn ControlApi,
        cutoff: Instant,
    ) -> Result<()> {
        self.refusal()?.get_or_insert_default();
        let observed = self.read_state(control, cutoff).await;
        let mut refusal = self.refusal()?;
        let state = &mut refusal.get_or_insert_default().state;
        *state = None;
        let (observed, _) = observed?;
        match *state.insert(observed) {
            InstanceState::Ready => Ok(()),
            state => Err(state.exec_refusal()),
        }
    }

    fn refusal(&self) -> Result<MutexGuard<'_, Option<WakeRefusal>>> {
        match self.refusal.lock() {
            Ok(refusal) => Ok(refusal),
            Err(_) => Err(Error::Unavailable),
        }
    }

    pub(crate) async fn reserve_supervisor(
        &self,
        deadline: Instant,
    ) -> Result<OwnedSemaphorePermit> {
        match timeout_at(deadline, self.limits.supervisors.clone().acquire_owned()).await {
            Ok(Ok(permit)) => Ok(permit),
            Ok(Err(_)) => Err(Error::Unavailable),
            Err(_) => Err(Error::DeadlineExpired),
        }
    }
}
