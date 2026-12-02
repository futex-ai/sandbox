//! Offline inspection of plane-specific authentication and route construction.

use std::collections::BTreeMap;

use super::{HttpsClient, Plane, Route};
use crate::{
    Agent37AdapterConfig, Agent37AdapterError, Agent37InstanceType, Agent37Profile, Agent37Region,
    Agent37SandboxBackend, Agent37Shape, transport::InstanceId,
};

fn config() -> Agent37AdapterConfig {
    let profile = Agent37Profile::new(
        "workspace",
        Agent37InstanceType::Default,
        Agent37Region::Us,
        Agent37Shape::TwoByFour,
        4,
    )
    .unwrap();
    Agent37AdapterConfig::new(
        "backend",
        "key-marker",
        BTreeMap::from([("general".to_owned(), profile)]),
    )
    .unwrap()
    .with_origins(
        "https://control.example.invalid:8443",
        "https://exec.example.invalid:8444",
    )
    .unwrap()
}

#[test]
fn exec_request_uses_only_the_pinned_exec_origin_and_raw_key() {
    let config = config();
    let control = HttpsClient::new(&config, Plane::Control, None).unwrap();
    let exec = HttpsClient::new(&config, Plane::Exec, None).unwrap();
    let id = InstanceId::try_from("aa123bb456".to_owned()).unwrap();
    let request = exec
        .request(Route::Exec(&id), None)
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(
        request.url().as_str(),
        "https://exec.example.invalid:8444/v1/instances/aa123bb456/exec"
    );
    assert_eq!(
        request.headers().get("x-agent37-key").unwrap(),
        "key-marker"
    );
    assert!(
        request
            .headers()
            .get("x-agent37-key")
            .unwrap()
            .is_sensitive()
    );
    assert_eq!(request.headers().get("authorization"), None);
    assert!(matches!(
        control.request(Route::Exec(&id), None),
        Err(Agent37AdapterError::InvalidRequest)
    ));
    assert!(matches!(
        exec.request(Route::Create, None),
        Err(Agent37AdapterError::InvalidRequest)
    ));
}

#[test]
fn invalid_trust_root_errors_omit_credentials_and_input() {
    let result = Agent37SandboxBackend::with_trust_root(config(), b"certificate-input-marker");
    assert!(matches!(result, Err(Agent37AdapterError::InvalidTrustRoot)));
    assert!(!format!("{result:?}").contains("certificate-input-marker"));
    assert!(!format!("{result:?}").contains("key-marker"));
}
