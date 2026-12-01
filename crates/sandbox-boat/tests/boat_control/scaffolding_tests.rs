//! Boat capability control calls and their wire acknowledgments.

use std::fmt::Debug;

use chrono::{TimeZone, Utc};
use sandbox_boat::{
    BoatAdapterError,
    control::{
        api::BoatControlApi,
        host::{BoatHostPortAccess, BoatHostPortRequest},
        network::{BoatNetworkInbound, BoatNetworkMode, BoatNetworkSource, BoatNetworkStatus},
        stop::{BoatStopRequest, BoatStopResponseStatus, BoatStopStatus},
        types::{BoatResumeRequest, BoatResumeStatus, BoatSandboxState, BoatUpdateSandboxRequest},
    },
};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    state::{CAPTURE_SOURCE, Override, STOP_ID},
    wire::Reply,
};

#[tokio::test]
async fn scaffolding_host_port_decodes_the_protected_url_without_logging_it() {
    let fixture = Fixture::start().await;
    let hosted = acknowledged(
        fixture
            .control(Default::default())
            .host_port(
                CAPTURE_SOURCE,
                BoatHostPortRequest {
                    port: 3000,
                    public: false,
                    localhost: true,
                    title: Some("Preview".to_owned()),
                },
            )
            .await,
    );
    assert_eq!(hosted.port, 3000);
    assert!(hosted.is_protected);
    assert_eq!(hosted.access, BoatHostPortAccess::Private);
    assert_eq!(
        hosted.url,
        "https://box-node-fixture-3000.on.boat.dev?_token=fixture-port-token"
    );
    let debug = format!("{hosted:?}");
    assert!(!debug.contains("on.boat.dev"));
    assert!(!debug.contains("fixture-port-token"));

    let calls = fixture.captured();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, "POST");
    assert_eq!(
        calls[0].path,
        format!("/api/v1/sandboxes/{CAPTURE_SOURCE}/host")
    );
    assert_eq!(
        calls[0].body,
        json!({"port":3000,"public":false,"localhost":true,"title":"Preview"})
    );
}

#[tokio::test]
async fn scaffolding_stop_without_force_returns_an_operation_that_can_be_read() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    let stopping = acknowledged(
        control
            .stop_sandbox(CAPTURE_SOURCE, BoatStopRequest {})
            .await,
    );
    assert_eq!(stopping.status, BoatStopResponseStatus::Archiving);
    assert_eq!(stopping.forced, Some(false));
    let operation = stopping.operation.unwrap();
    assert_eq!(operation.id.as_deref(), Some(STOP_ID));
    assert_eq!(operation.status, BoatStopStatus::Pending);
    assert_eq!(stopping.sandbox.unwrap().state, BoatSandboxState::Archiving);
    assert!(!format!("{operation:?}").contains(STOP_ID));

    let status = acknowledged(control.get_stop(CAPTURE_SOURCE, STOP_ID).await);
    assert_eq!(status.id.as_deref(), Some(STOP_ID));
    assert_eq!(status.status, BoatStopStatus::Pending);
    assert_eq!(status.forced, Some(false));

    let calls = fixture.captured();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].method, "POST");
    assert_eq!(
        calls[0].path,
        format!("/api/v1/sandboxes/{CAPTURE_SOURCE}/stop")
    );
    assert_eq!(calls[0].body, json!({}));
    assert_eq!(calls[1].method, "GET");
    assert_eq!(
        calls[1].path,
        format!("/api/v1/sandboxes/{CAPTURE_SOURCE}/stops/{STOP_ID}")
    );
    assert_eq!(calls[1].body, serde_json::Value::Null);
}

#[tokio::test]
async fn scaffolding_resume_accepts_running_and_queued_acknowledgments() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    let request = BoatResumeRequest {
        no_env: true,
        ttl_seconds: 900,
    };
    let running = acknowledged(
        control
            .resume_sandbox(CAPTURE_SOURCE, request.clone())
            .await,
    );
    assert_eq!(running.status, BoatResumeStatus::Running);
    let sandbox = running.sandbox.unwrap();
    assert_eq!(sandbox.id, CAPTURE_SOURCE);
    assert_eq!(sandbox.state, BoatSandboxState::Ready);
    assert_eq!(sandbox.ttl_seconds, Some(900));

    let path = format!("/api/v1/sandboxes/{CAPTURE_SOURCE}/resume");
    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "POST".to_owned(),
        path: path.clone(),
        reply: Reply::json(
            202,
            json!({"ok":true,"type":"sandbox.resuming","id":CAPTURE_SOURCE,
                "status":"resuming","sandbox":{"id":CAPTURE_SOURCE,"state":"provisioning"}}),
        ),
    });
    let queued = acknowledged(control.resume_sandbox(CAPTURE_SOURCE, request).await);
    assert_eq!(queued.status, BoatResumeStatus::Resuming);
    assert_eq!(
        queued.sandbox.unwrap().state,
        BoatSandboxState::Provisioning
    );

    let calls = fixture.captured();
    assert_eq!(calls.len(), 2);
    for call in calls {
        assert_eq!(call.method, "POST");
        assert_eq!(call.path, path);
        assert_eq!(call.body, json!({"noEnv":true,"ttlSeconds":900}));
    }
}

#[tokio::test]
async fn scaffolding_patch_sends_only_ttl_and_decodes_sandbox_state() {
    let fixture = Fixture::start().await;
    {
        let mut state = fixture.state.lock().unwrap();
        state.deadline_clock = || Utc.with_ymd_and_hms(2026, 11, 28, 17, 50, 0).unwrap();
        let row = state.sandboxes.get_mut(CAPTURE_SOURCE).unwrap();
        row["subdomain"] = json!("private-sandbox");
        row["holdsCreatorLogins"] = json!(true);
        row["stop"] = json!({"status":"completed","forced":false});
        row["dataExpiredAt"] = json!(null);
        row["desktopUrl"] = json!("https://desktop.test/?_token=desktop-token");
        row["labels"] = json!({"test":"private-label"});
    }
    let updated = acknowledged(
        fixture
            .control(Default::default())
            .update_sandbox(
                CAPTURE_SOURCE,
                BoatUpdateSandboxRequest { ttl_seconds: 600 },
            )
            .await,
    );
    assert_eq!(updated.id, CAPTURE_SOURCE);
    assert_eq!(updated.state, BoatSandboxState::Ready);
    assert_eq!(updated.ttl_seconds, Some(600));
    assert_eq!(updated.subdomain.as_deref(), Some("private-sandbox"));
    assert_eq!(updated.snapshots, Some(true));
    assert_eq!(
        updated.archive_after.as_deref(),
        Some("2026-11-28T18:00:00Z")
    );
    assert_eq!(updated.data_expired_at, None);
    assert_eq!(updated.holds_creator_logins, Some(true));
    let stop = updated.stop.as_ref().unwrap();
    assert_eq!(stop.status, BoatStopStatus::Completed);
    assert_eq!(stop.id, None);
    let debug = format!("{updated:?}");
    for secret in ["desktop-token", "private-sandbox", "private-label"] {
        assert!(!debug.contains(secret));
    }
    let calls = fixture.captured();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, "PATCH");
    assert_eq!(calls[0].path, format!("/api/v1/sandboxes/{CAPTURE_SOURCE}"));
    assert_eq!(calls[0].body, json!({"ttlSeconds":600}));
}

#[tokio::test]
async fn scaffolding_network_read_decodes_policy_without_logging_destinations() {
    let fixture = Fixture::start().await;
    fixture
        .state
        .lock()
        .unwrap()
        .sandboxes
        .get_mut(CAPTURE_SOURCE)
        .unwrap()["network"] = json!({"mode":"allow","allow":["workspace-private.test"],"inbound":"boat-only",
            "status":"enforced","source":"environment","apiBound":true,
            "updatedAt":"2026-11-28T17:00:00Z"});

    let policy = acknowledged(
        fixture
            .control(Default::default())
            .get_network_policy(CAPTURE_SOURCE)
            .await,
    );
    assert_eq!(policy.mode, BoatNetworkMode::Allow);
    assert_eq!(policy.allow, ["workspace-private.test"]);
    assert_eq!(policy.inbound, Some(BoatNetworkInbound::BoatOnly));
    assert_eq!(policy.status, BoatNetworkStatus::Enforced);
    assert_eq!(policy.source, Some(BoatNetworkSource::Environment));
    assert_eq!(policy.api_bound, Some(true));
    assert_eq!(policy.updated_at.as_deref(), Some("2026-11-28T17:00:00Z"));
    assert!(!format!("{policy:?}").contains("workspace-private.test"));

    let calls = fixture.captured();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, "GET");
    assert_eq!(
        calls[0].path,
        format!("/api/v1/sandboxes/{CAPTURE_SOURCE}/network")
    );
    assert_eq!(calls[0].body, serde_json::Value::Null);
}

#[tokio::test]
async fn scaffolding_control_refuses_unsafe_mutation_payloads_before_dispatch() {
    let fixture = Fixture::start().await;
    let control = fixture.control(Default::default());
    for (port, public) in [(3000, true), (0, false)] {
        let result = control
            .host_port(
                CAPTURE_SOURCE,
                BoatHostPortRequest {
                    port,
                    public,
                    localhost: false,
                    title: None,
                },
            )
            .await;
        assert!(matches!(result, Err(BoatAdapterError::InvalidRequest)));
    }
    for (no_env, ttl_seconds) in [(false, 900), (true, 0), (true, 2_592_001)] {
        let result = control
            .resume_sandbox(
                CAPTURE_SOURCE,
                BoatResumeRequest {
                    no_env,
                    ttl_seconds,
                },
            )
            .await;
        assert!(matches!(result, Err(BoatAdapterError::InvalidRequest)));
    }
    for ttl_seconds in [0, 2_592_001] {
        let result = control
            .update_sandbox(CAPTURE_SOURCE, BoatUpdateSandboxRequest { ttl_seconds })
            .await;
        assert!(matches!(result, Err(BoatAdapterError::InvalidRequest)));
    }
    assert_eq!(fixture.captured().len(), 0);
}

fn acknowledged<T: Debug>(result: Result<T, BoatAdapterError>) -> T {
    assert!(
        result.is_ok(),
        "expected provider acknowledgment, got {result:?}"
    );
    result.unwrap()
}
