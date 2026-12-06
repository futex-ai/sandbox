//! Fixtures for exercising the public port ingress capability over TLS.

use sandbox_interface::{BackendPortIngressRequest, Error, PortIngress, ProviderRef, Result};
use serde_json::{Value, json};

use super::support::{
    fixture::Fixture,
    port_tokens::{Lease, Record, StoredToken},
    state::MACHINE_ID,
};

pub(super) const PORT: u16 = 4173;
pub(super) const FOREIGN_OWNER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

pub(super) async fn ready() -> Fixture {
    let fixture = Fixture::start().await;
    let mut machine = fixture.machine(MACHINE_ID);
    machine["metadata"]["sandbox.lifetime"] = json!("idle_auto_pause");
    fixture.put_machine(machine);
    fixture
}

pub(super) fn request(port: u16) -> BackendPortIngressRequest {
    BackendPortIngressRequest {
        sandbox_provider_ref: ProviderRef::new(MACHINE_ID),
        port,
    }
}

pub(super) fn path() -> String {
    format!("/v1/machines/{MACHINE_ID}/ports")
}

pub(super) fn posts(fixture: &Fixture) -> Vec<Value> {
    let path = path();
    fixture
        .captured()
        .into_iter()
        .filter(|call| call.method == "POST" && call.path == path)
        .map(|call| call.body)
        .collect()
}

pub(super) fn actions(fixture: &Fixture) -> Vec<String> {
    fixture.runtime(|runtime| runtime.ports.tokens.actions.clone())
}

pub(super) fn unavailable(outcome: Result<PortIngress>) {
    assert!(
        matches!(outcome, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{outcome:?}"
    );
}

pub(super) fn active_lease(fixture: &Fixture) {
    fixture.runtime(|runtime| {
        runtime.ports.tokens.records.insert(
            (MACHINE_ID.to_owned(), PORT),
            Record {
                stored: None,
                lease: Some(Lease {
                    owner: FOREIGN_OWNER.to_owned(),
                    active: true,
                }),
            },
        );
    });
}

pub(super) fn stored(publication: &str, token: &str) -> StoredToken {
    StoredToken {
        publication: publication.to_owned(),
        token: token.to_owned(),
    }
}

pub(super) fn credential(ingress: &PortIngress) -> &str {
    ingress
        .credential()
        .expect("private port credential")
        .value()
}
