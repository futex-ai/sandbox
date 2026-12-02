//! Bound concurrent exec calls and detached supervisors per instance.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

use tokio::sync::Semaphore;

use crate::error::{Error, Result};

use super::InstanceId;

const CALLS: usize = 12;
const SUPERVISORS: usize = 8;

#[derive(Default)]
pub(super) struct ExecLimits(Mutex<HashMap<InstanceId, Weak<InstanceLimits>>>);

pub(crate) struct InstanceLimits {
    pub(super) calls: Semaphore,
    pub(crate) supervisors: Arc<Semaphore>,
}

impl ExecLimits {
    pub(super) fn for_instance(&self, id: &InstanceId) -> Result<Arc<InstanceLimits>> {
        let Ok(mut instances) = self.0.lock() else {
            return Err(Error::Unavailable);
        };
        if let Some(limits) = instances.get(id).and_then(Weak::upgrade) {
            return Ok(limits);
        }
        instances.retain(|_, limits| limits.strong_count() != 0);
        let limits = Arc::new(InstanceLimits {
            calls: Semaphore::new(CALLS),
            supervisors: Arc::new(Semaphore::new(SUPERVISORS)),
        });
        instances.insert(id.clone(), Arc::downgrade(&limits));
        Ok(limits)
    }
}
