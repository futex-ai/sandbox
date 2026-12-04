//! Runtime transport reply limits, authentication, and diagnostic redaction.

use std::{sync::Arc, time::Duration};

use futures_util::{StreamExt, stream};
use sandbox_instabox::{
    InstaboxAdapterError,
    transport::{
        runtime::{ExecCommand, InstaboxByteStream, InstaboxRuntimeTransport, RuntimeRequest},
        runtime_route::RuntimeRoute,
        settings::InstaboxHttpSettings,
    },
};
use sandbox_interface::{Error, SandboxProcesses};
use serde_json::json;
use tokio::sync::Notify;

use super::{
    runtime_process_tests::request,
    support::{
        fixture::Fixture,
        state::{MACHINE_ID, provider_error},
        wire::{Body, Reply, Segment},
    },
};

pub(super) const EXEC: &str = "/v1/machines/m_abcdefghijklmnopqrstuvwxyz/exec";

#[tokio::test]
async fn undocumented_or_missing_exec_refusal_evidence_stays_ambiguous() {
    for reply in [
        Reply::json(403, json!({})),
        provider_error(409, "operation_conflict", true, None, None),
        provider_error(429, "unknown", true, None, None),
        provider_error(503, "host_unavailable", true, None, None),
    ] {
        let fixture = Fixture::start().await;
        fixture.reply_once("POST", EXEC, reply);
        let result = fixture
            .transport(Default::default())
            .exec(trusted_request(MACHINE_ID), 1024)
            .await;
        assert!(
            matches!(result, Err(InstaboxAdapterError::DeliveryAmbiguous)),
            "{result:?}"
        );
    }
}

pub(super) fn trusted_request(machine: &str) -> RuntimeRequest {
    RuntimeRequest {
        route: RuntimeRoute::Exec(machine.to_owned()),
        command: ExecCommand::new(
            "/private/path private-command".to_owned(),
            Some("private-input".to_owned()),
        )
        .unwrap(),
        timeout: Duration::from_secs(200),
    }
}

#[tokio::test]
async fn full_quota_and_machine_not_running_after_the_gate_map_to_backend_unavailability() {
    for (status, code) in [(429, "quota_exceeded"), (409, "machine_not_running")] {
        let fixture = Fixture::start().await;
        fixture.reply_once("POST", EXEC, provider_error(status, code, true, None, None));
        let result = fixture.backend().stream_process(request()).await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { backend_id }) if backend_id == "fixture-backend")
        );
        assert_eq!(
            fixture
                .captured()
                .iter()
                .filter(|row| row.path == EXEC && row.body.get("stdin").is_some())
                .count(),
            1
        );
        assert_eq!(
            fixture.runtime(|runtime| runtime.actions.clone()),
            ["abandon"]
        );
    }
}

#[tokio::test]
async fn exec_is_not_replayed_after_a_truncated_or_oversized_reply() {
    for body in [
        Body::Incomplete {
            declared_length: 60,
            prefix: b"{".to_vec(),
            stalled: None,
        },
        Body::Chunked(vec![vec![b' '; 100], vec![b' '; 100]]),
    ] {
        let fixture = Fixture::start().await;
        fixture.reply_once(
            "POST",
            EXEC,
            Reply {
                status: 200,
                headers: Vec::new(),
                body,
            },
        );
        let result = fixture
            .transport(Default::default())
            .exec(trusted_request(MACHINE_ID), 128)
            .await;
        assert!(matches!(
            result,
            Err(InstaboxAdapterError::DeliveryAmbiguous)
        ));
        let capture = fixture.captured();
        assert_eq!(capture.len(), 1);
        assert_eq!(capture[0].body["timeoutSeconds"], 200);
        assert_eq!(capture[0].body["noHistory"], true);
        assert!(!capture[0].headers.contains_key("idempotency-key"));
    }
}

#[tokio::test]
async fn runtime_route_rejects_unsafe_machine_ids_before_credential_dispatch() {
    let fixture = Fixture::start().await;
    let result = fixture
        .transport(Default::default())
        .exec(trusted_request("../private"), 1024)
        .await;
    assert!(matches!(result, Err(InstaboxAdapterError::InvalidRequest)));
    assert!(fixture.captured().is_empty());
}

#[test]
fn runtime_command_request_route_and_stream_debug_hide_exact_payloads() {
    let request = trusted_request("m_private");
    let byte_stream =
        InstaboxByteStream::new(Box::pin(stream::iter([Ok(b"private-output".to_vec())])));
    for text in [
        format!("{request:?} {byte_stream:?}"),
        format!("{request:#?} {byte_stream:#?}"),
    ] {
        for sensitive in [
            "m_private",
            "/private/path",
            "private-command",
            "private-input",
            "private-output",
        ] {
            assert!(!text.contains(sensitive));
        }
        assert!(text.contains("cmd_bytes"));
        assert!(text.contains("stdin_bytes"));
    }
}

#[tokio::test]
async fn verified_runtime_sse_outlives_the_controls_whole_request_budget() {
    let fixture = Fixture::start().await;
    let gates = (0..4).map(|_| Arc::new(Notify::new())).collect::<Vec<_>>();
    let mut segments = vec![Segment {
        bytes: b"open".to_vec(),
        wait: None,
        sent: None,
    }];
    for (index, gate) in gates.iter().enumerate() {
        segments.push(Segment {
            bytes: vec![b'0' + index as u8],
            wait: Some(gate.clone()),
            sent: None,
        });
    }
    fixture.reply_once(
        "POST",
        EXEC,
        Reply {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/event-stream".to_owned())],
            body: Body::Streaming {
                segments,
                stall: false,
            },
        },
    );
    let transport = fixture.transport(InstaboxHttpSettings {
        connect_timeout: Duration::from_secs(1),
        read_timeout: Duration::from_secs(1),
        request_timeout: Duration::from_secs(1),
        ..Default::default()
    });
    let mut bytes = transport.stream(trusted_request(MACHINE_ID)).await.unwrap();
    assert_eq!(bytes.next().await.unwrap().unwrap(), b"open");
    tokio::time::pause();
    let keeper = tokio::spawn(async {
        loop {
            tokio::task::yield_now().await;
        }
    });
    for (index, gate) in gates.into_iter().enumerate() {
        tokio::time::advance(Duration::from_millis(400)).await;
        gate.notify_one();
        assert!(matches!(bytes.next().await, Some(Ok(bytes)) if bytes == vec![b'0' + index as u8]));
    }
    assert!(bytes.next().await.is_none());
    keeper.abort();
    tokio::time::resume();
}
