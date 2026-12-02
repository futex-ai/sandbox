//! State mapping with the original one-shot deadline.

use sandbox_interface::{SandboxLifetime, SandboxState};

use crate::{
    control::{Instance, InstanceStatus},
    error::{Error, Result},
};

use super::Agent37Clock;

/// Instance state with the cause retained for failed instances.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum InstanceState {
    /// The instance is running.
    Ready,
    /// The instance is starting or updating.
    Creating,
    /// A resumable instance is asleep or changing power state.
    Paused,
    /// Deletion is in progress or the one-shot deadline has passed.
    Destroying,
    /// The provider reports that the instance is deleted.
    Destroyed,
    /// The instance failed for the specified reason.
    Failed(FailureReason),
}

/// The reason that the instance maps to a failed sandbox.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum FailureReason {
    /// The provider reports that the instance failed.
    Provider,
    /// The live settings differ from the recorded settings.
    SettingsConflict,
    /// A one-shot instance is asleep, stopped, or changing power state.
    PausedOneShot,
}

impl InstanceState {
    /// Returns the state exposed by the sandbox interface.
    pub(super) fn sandbox_state(self) -> SandboxState {
        match self {
            Self::Ready => SandboxState::Ready,
            Self::Creating => SandboxState::Creating,
            Self::Paused => SandboxState::Paused,
            Self::Destroying => SandboxState::Destroying,
            Self::Destroyed => SandboxState::Destroyed,
            Self::Failed(_) => SandboxState::Failed,
        }
    }
}

/// Maps a missed one-shot deadline to destroying before mapping provider states.
pub(super) fn state(
    instance: &Instance,
    lifetime: Option<SandboxLifetime>,
    clock: &dyn Agent37Clock,
    settings_conflict: bool,
) -> Result<SandboxState> {
    classify(instance, lifetime, clock, settings_conflict).map(InstanceState::sandbox_state)
}

/// Maps the provider state and retains the cause of a failure for eligibility checks.
pub(super) fn classify(
    instance: &Instance,
    lifetime: Option<SandboxLifetime>,
    clock: &dyn Agent37Clock,
    settings_conflict: bool,
) -> Result<InstanceState> {
    let one_shot = if let Some(SandboxLifetime::OneShot { max_lifetime }) = lifetime {
        let Some(deadline) = instance.created.checked_add(max_lifetime.as_secs()) else {
            return Err(Error::Unavailable);
        };
        if clock.unix_seconds() >= deadline {
            return Ok(InstanceState::Destroying);
        }
        true
    } else {
        false
    };

    Ok(match instance.status {
        InstanceStatus::Deleting => InstanceState::Destroying,
        InstanceStatus::Deleted => InstanceState::Destroyed,
        _ if settings_conflict => InstanceState::Failed(FailureReason::SettingsConflict),
        InstanceStatus::Running => InstanceState::Ready,
        InstanceStatus::Provisioning
        | InstanceStatus::Starting
        | InstanceStatus::Restarting
        | InstanceStatus::Updating => InstanceState::Creating,
        InstanceStatus::Sleeping
        | InstanceStatus::Waking
        | InstanceStatus::Stopping
        | InstanceStatus::Stopped
            if one_shot =>
        {
            InstanceState::Failed(FailureReason::PausedOneShot)
        }
        InstanceStatus::Sleeping
        | InstanceStatus::Waking
        | InstanceStatus::Stopping
        | InstanceStatus::Stopped => InstanceState::Paused,
        InstanceStatus::Failed => InstanceState::Failed(FailureReason::Provider),
    })
}

#[cfg(test)]
#[path = "../_tests_/state_tests.rs"]
mod state_tests;
