//! Transport failure classification and credential isolation on new routes.

use std::{sync::Arc, time::Duration};

use sandbox_boat::{
    BoatAdapterError,
    control::{
        api::BoatControlApi,
        client::ReqwestBoatControlApi,
        host::BoatHostPortRequest,
        stop::BoatStopRequest,
        types::{BoatResumeRequest, BoatUpdateSandboxRequest},
    },
    transport::{http::ReqwestBoatHttpTransport, settings::BoatHttpSettings},
};
use serde_json::json;

use super::support::{
    fixture::{Fixture, config},
    state::{CAPTURE_SOURCE, Override, STOP_ID},
    wire::Reply,
};

const BODY_SECRET: &str = "private-body-value";
const HOST_SECRET: &str = "private-url-token";
const PATH_SECRET: &str = "/private/workload/path";

#[tokio::test]
async fn scaffolding_routes_refuse_redirects_without_leaking_credentials() {
    let fixture = Fixture::start().await;
    let target = Fixture::start().await;
    let mut roots = fixture.ca.clone();
    roots.extend_from_slice(&target.ca);
    let transport = ReqwestBoatHttpTransport::with_settings(
        config(&fixture.origin),
        Default::default(),
        Some(&roots),
    )
    .unwrap();
    let control = ReqwestBoatControlApi::with_transport(Arc::new(transport));

    for call in Call::ALL {
        let mut reply = echo(307);
        reply.headers.push((
            "Location".to_owned(),
            format!("{}/api/v1/limits?_token={HOST_SECRET}", target.origin),
        ));
        check_fault(&fixture, &control, call, Fault::Redirect, reply).await;
    }
    assert_eq!(target.captured().len(), 0);
}

#[tokio::test]
async fn scaffolding_routes_reject_oversized_bodies_without_exposing_content() {
    let fixture = Fixture::start().await;
    let control = fixture.control(BoatHttpSettings {
        max_response_bytes: 64,
        ..Default::default()
    });

    for call in Call::ALL {
        let mut reply = echo(call.success_status());
        reply
            .headers
            .push(("Transfer-Encoding".to_owned(), "chunked".to_owned()));
        assert!(reply.body.len() > 64);
        check_fault(&fixture, &control, call, Fault::Oversized, reply).await;
    }
}

#[tokio::test]
async fn scaffolding_routes_reject_malformed_bodies_without_exposing_content() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());

    for call in Call::ALL {
        let mut reply = echo(call.success_status());
        reply.body.pop();
        check_fault(&fixture, &control, call, Fault::Malformed, reply).await;
    }
}

#[tokio::test]
async fn scaffolding_timeouts_are_retryable_for_reads_and_ambiguous_for_mutations() {
    let fixture = Fixture::start().await;
    let control = fixture.control(BoatHttpSettings {
        connect_timeout: Duration::from_secs(1),
        read_timeout: Duration::from_millis(50),
        request_timeout: Duration::from_secs(1),
        ..Default::default()
    });

    for call in Call::ALL {
        let mut reply = echo(call.success_status());
        reply.stall = true;
        check_fault(&fixture, &control, call, Fault::Timeout, reply).await;
    }
}

#[tokio::test]
async fn scaffolding_routes_reject_unsafe_identifiers_before_dispatch() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    for call in Call::ALL {
        let result = call.send(&control, "bx_abcdefgh/../limits", STOP_ID).await;
        assert!(
            matches!(result, Err(BoatAdapterError::InvalidRequest)),
            "{call:?}"
        );
    }
    for stop_id in [
        "",
        ".",
        "..",
        "%2e%2e",
        "stop/id",
        "stop%2fid",
        "stop?query",
        "stop#part",
    ] {
        let result = Call::StopStatus
            .send(&control, CAPTURE_SOURCE, stop_id)
            .await;
        assert!(
            matches!(result, Err(BoatAdapterError::InvalidRequest)),
            "{stop_id}"
        );
    }
    assert_eq!(fixture.captured().len(), 0);
}

#[tokio::test]
async fn scaffolding_stop_read_rejects_an_acknowledgment_for_another_operation() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    let reply = Reply::json(
        200,
        json!({"ok":true,"type":"stop.status","id":CAPTURE_SOURCE,
            "stop":{"id":"stop_different","status":"completed"}}),
    );
    check_fault(
        &fixture,
        &control,
        Call::StopStatus,
        Fault::Malformed,
        reply,
    )
    .await;
}

#[derive(Clone, Copy, Debug)]
enum Call {
    Host,
    Stop,
    StopStatus,
    Resume,
    Update,
    Network,
}

impl Call {
    const ALL: [Self; 6] = [
        Self::Host,
        Self::Stop,
        Self::StopStatus,
        Self::Resume,
        Self::Update,
        Self::Network,
    ];

    fn target(self) -> (&'static str, String) {
        let sandbox = format!("/api/v1/sandboxes/{CAPTURE_SOURCE}");
        match self {
            Self::Host => ("POST", format!("{sandbox}/host")),
            Self::Stop => ("POST", format!("{sandbox}/stop")),
            Self::StopStatus => ("GET", format!("{sandbox}/stops/{STOP_ID}")),
            Self::Resume => ("POST", format!("{sandbox}/resume")),
            Self::Update => ("PATCH", sandbox),
            Self::Network => ("GET", format!("{sandbox}/network")),
        }
    }

    fn success_status(self) -> u16 {
        match self {
            Self::Stop => 202,
            _ => 200,
        }
    }

    async fn send(
        self,
        control: &dyn BoatControlApi,
        sandbox_id: &str,
        stop_id: &str,
    ) -> Result<(), BoatAdapterError> {
        match self {
            Self::Host => {
                control
                    .host_port(
                        sandbox_id,
                        BoatHostPortRequest {
                            port: 3000,
                            public: false,
                            localhost: false,
                            title: None,
                        },
                    )
                    .await?;
            }
            Self::Stop => {
                control.stop_sandbox(sandbox_id, BoatStopRequest {}).await?;
            }
            Self::StopStatus => {
                control.get_stop(sandbox_id, stop_id).await?;
            }
            Self::Resume => {
                control
                    .resume_sandbox(
                        sandbox_id,
                        BoatResumeRequest {
                            no_env: true,
                            ttl_seconds: 900,
                        },
                    )
                    .await?;
            }
            Self::Update => {
                control
                    .update_sandbox(sandbox_id, BoatUpdateSandboxRequest { ttl_seconds: 600 })
                    .await?;
            }
            Self::Network => {
                control.get_network_policy(sandbox_id).await?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Fault {
    Redirect,
    Oversized,
    Malformed,
    Timeout,
}

async fn check_fault(
    fixture: &Fixture,
    control: &dyn BoatControlApi,
    call: Call,
    fault: Fault,
    reply: Reply,
) {
    let (method, path) = call.target();
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: method.to_owned(),
        path: path.clone(),
        reply,
    });
    let result = call.send(control, CAPTURE_SOURCE, STOP_ID).await;
    let expected = match (method, fault) {
        ("GET", Fault::Redirect | Fault::Timeout) => {
            matches!(result, Err(BoatAdapterError::Unavailable))
        }
        ("GET", Fault::Oversized) => matches!(result, Err(BoatAdapterError::ResponseTooLarge)),
        ("GET", Fault::Malformed) => matches!(result, Err(BoatAdapterError::InvalidResponse)),
        _ => matches!(result, Err(BoatAdapterError::DeliveryAmbiguous)),
    };
    assert!(expected, "{call:?} with {fault:?}: {result:?}");
    let error = result.unwrap_err();
    let diagnostic = format!("{error} {error:?}");
    for secret in ["fixture-key", BODY_SECRET, HOST_SECRET, PATH_SECRET] {
        assert!(!diagnostic.contains(secret), "{call:?} with {fault:?}");
    }
    let captured = fixture.captured();
    let count = captured
        .iter()
        .filter(|request| request.method == method && request.path == path)
        .count();
    assert_eq!(count, 1, "{call:?} with {fault:?}");
}

fn echo(status: u16) -> Reply {
    Reply::json(
        status,
        json!({"message":BODY_SECRET, "url":format!("https://fixture.test/?_token={HOST_SECRET}"),
            "path":PATH_SECRET}),
    )
}
