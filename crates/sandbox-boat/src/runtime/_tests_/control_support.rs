//! A running sandbox for unit tests that exercise the trusted runtime.

use std::sync::Arc;

use unimock::{MockFn, Unimock, matching};

use crate::control::{
    api::{BoatControlApi, BoatControlApiMock},
    types::{BoatSandbox, BoatSandboxState},
};

/// Allows only the sandbox read that each runtime call needs.
pub(crate) fn ready_control() -> Arc<dyn BoatControlApi> {
    Arc::new(Unimock::new(
        BoatControlApiMock::get_sandbox
            .each_call(matching!(_))
            .answers(&|_, id| {
                Ok(BoatSandbox {
                    id: id.to_owned(),
                    state: BoatSandboxState::Ready,
                    labels: Default::default(),
                    machine_type: None,
                    ttl_seconds: None,
                    snapshots: None,
                    monitoring: None,
                    subdomain: None,
                    archive_after: None,
                    stop: None,
                    data_expired_at: None,
                    holds_creator_logins: None,
                })
            }),
    ))
}
