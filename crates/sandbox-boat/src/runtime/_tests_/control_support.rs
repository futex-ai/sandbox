//! Isolated provider fixtures for unit tests of the trusted runtime.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use unimock::{MockFn, Unimock, matching};

use crate::control::{
    api::{BoatControlApi, BoatControlApiMock},
    types::{BoatSandbox, BoatSandboxState},
};

/// Gives each mock provider independent sandbox identities and reservations.
pub(crate) fn mock_origin() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("https://boat-{id}.test")
}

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
