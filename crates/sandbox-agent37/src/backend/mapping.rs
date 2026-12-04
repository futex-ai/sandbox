//! State mapping with the original one-shot deadline.

use sandbox_interface::{SandboxLifetime, SandboxState};

use crate::{
    control::{Instance, InstanceStatus},
    error::{Error, Result},
};

use super::{Agent37Clock, identity::MetadataKeys};

/// Instance state with the cause retained for failures and deadlines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InstanceState {
    /// The instance is running.
    Ready,
    /// The instance is starting or updating.
    Creating,
    /// A resumable instance is asleep or changing power state.
    Paused,
    /// Provider deletion is in progress.
    Destroying,
    /// The one-shot deadline has passed.
    OneShotExpired,
    /// The provider reports that the instance is deleted.
    Destroyed,
    /// The instance failed for the specified reason.
    Failed(FailureReason),
}

/// The reason that the instance maps to a failed sandbox.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FailureReason {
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
            Self::Destroying | Self::OneShotExpired => SandboxState::Destroying,
            Self::Destroyed => SandboxState::Destroyed,
            Self::Failed(_) => SandboxState::Failed,
        }
    }

    /// Reports the state after an exec refusal.
    pub(crate) fn exec_refusal(self) -> Error {
        match self {
            Self::Ready => Error::Unavailable,
            Self::Destroyed => Error::NotFound,
            Self::OneShotExpired => Error::OneShotExpired,
            _ => Error::RuntimeStateConflict {
                state: self.sandbox_state(),
            },
        }
    }
}

/// Uses the deployment's metadata rules before and during a runtime call.
pub(crate) struct RuntimeStateCheck(String);

impl RuntimeStateCheck {
    pub(super) fn new(metadata_key_prefix: &str) -> Self {
        Self(metadata_key_prefix.to_owned())
    }

    /// Checks the instance state and returns its one-shot deadline, if any.
    pub(crate) fn classify(
        &self,
        instance: &Instance,
        clock: &dyn Agent37Clock,
    ) -> Result<(InstanceState, Option<u64>)> {
        let keys = MetadataKeys::new(&self.0);
        let metadata = instance.metadata.as_ref();
        let lifetime = keys.lifetime(metadata);
        let conflict = lifetime.is_none()
            || keys.text(metadata, "settings").is_none()
            || keys.text(metadata, "network") != Some("open")
            || match keys.settings_conflict(instance) {
                Ok(conflict) => conflict,
                Err(_) => return Err(Error::Unavailable),
            };
        let state = classify(instance, lifetime, clock, conflict)?;
        Ok((state, one_shot_deadline(instance, lifetime)?))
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
    let deadline = one_shot_deadline(instance, lifetime)?;
    if deadline.is_some_and(|end| clock.unix_seconds() >= end) {
        return Ok(InstanceState::OneShotExpired);
    }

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
            if deadline.is_some() =>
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

fn one_shot_deadline(
    instance: &Instance,
    lifetime: Option<SandboxLifetime>,
) -> Result<Option<u64>> {
    match lifetime {
        Some(SandboxLifetime::OneShot { max_lifetime }) => instance
            .created
            .checked_add(max_lifetime.as_secs())
            .map(Some)
            .ok_or(Error::Unavailable),
        _ => Ok(None),
    }
}

#[cfg(test)]
#[path = "../_tests_/state_tests.rs"]
mod state_tests;
