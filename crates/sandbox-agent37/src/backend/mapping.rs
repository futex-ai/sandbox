//! State mapping with the original one-shot deadline.

use sandbox_interface::{SandboxLifetime, SandboxState};

use crate::{
    control::{Instance, InstanceStatus},
    error::{Error, Result},
};

use super::Agent37Clock;

/// Maps a missed one-shot deadline to destroying before mapping provider states.
pub(super) fn state(
    instance: &Instance,
    lifetime: Option<SandboxLifetime>,
    clock: &dyn Agent37Clock,
    settings_conflict: bool,
) -> Result<SandboxState> {
    let one_shot = if let Some(SandboxLifetime::OneShot { max_lifetime }) = lifetime {
        let Some(deadline) = instance.created.checked_add(max_lifetime.as_secs()) else {
            return Err(Error::Unavailable);
        };
        if clock.unix_seconds() >= deadline {
            return Ok(SandboxState::Destroying);
        }
        true
    } else {
        false
    };

    Ok(match instance.status {
        InstanceStatus::Deleting => SandboxState::Destroying,
        InstanceStatus::Deleted => SandboxState::Destroyed,
        _ if settings_conflict => SandboxState::Failed,
        InstanceStatus::Running => SandboxState::Ready,
        InstanceStatus::Provisioning
        | InstanceStatus::Starting
        | InstanceStatus::Restarting
        | InstanceStatus::Updating => SandboxState::Creating,
        // A one-shot cannot use sleep, stop, or wake to continue work.
        InstanceStatus::Sleeping
        | InstanceStatus::Waking
        | InstanceStatus::Stopping
        | InstanceStatus::Stopped
            if one_shot =>
        {
            SandboxState::Failed
        }
        InstanceStatus::Sleeping
        | InstanceStatus::Waking
        | InstanceStatus::Stopping
        | InstanceStatus::Stopped => SandboxState::Paused,
        InstanceStatus::Failed => SandboxState::Failed,
    })
}

#[cfg(test)]
#[path = "../_tests_/state_tests.rs"]
mod state_tests;
