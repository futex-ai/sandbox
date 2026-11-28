//! Resumable create payloads, acknowledgment checks, and recover-only identity.

use sandbox_boat::{
    BoatAdapterError, BoatRuntimeConventions,
    control::{
        api::BoatControlApi,
        types::{BoatCreateSandbox, BoatLabels},
    },
};
use sandbox_interface::{BackendCreateSandboxRequest, Error, SandboxLifecycle, SandboxLifetime};
use serde_json::{Value, json};

use super::support::{
    fixture::Fixture,
    requests,
    resumable_fixture::IDLE_TTL,
    state::{Override, error},
    wire::Reply,
};

const CREATED_ID: &str = "bx_22222222";
const CREATE_PATH: &str = "/api/v1/sandboxes";
type SandboxEdit = fn(&mut Value);

#[tokio::test]
async fn idle_create_sends_configured_settings_and_verifies_snapshots() {
    let fixture = fixture().await;
    let request = idle_request();
    let created = fixture.backend.create_sandbox(request.clone()).await;
    let calls = fixture.captured();
    assert_eq!(
        calls
            .iter()
            .map(|call| call.method.as_str())
            .collect::<Vec<_>>(),
        ["POST", "GET"]
    );
    let created = created.unwrap();
    assert_eq!(created.provider_ref.as_str(), CREATED_ID);
    assert_eq!(calls[0].path, CREATE_PATH);
    assert_eq!(calls[0].body["ttlSeconds"], IDLE_TTL);
    assert_eq!(calls[0].body["snapshots"], true);
    assert_eq!(calls[0].body["noEnv"], true);
    assert_eq!(calls[0].body["monitoring"], false);
    assert_eq!(
        calls[0].body["labels"]["sandbox.lifetime"],
        "idle_auto_pause"
    );
    assert_eq!(calls[0].body["labels"].get("sandbox.ttl"), None);
    assert_eq!(
        calls[0].body["labels"]["sandbox.operation"],
        request.operation_id.to_string()
    );
    assert_eq!(calls[1].path, format!("{CREATE_PATH}/{CREATED_ID}"));
}

#[tokio::test]
async fn idle_create_snapshot_check_failures_are_delivery_ambiguous() {
    let disabled: SandboxEdit = |row| row["snapshots"] = json!(false);
    let unknown: SandboxEdit = |row| row["snapshots"] = Value::Null;
    for (case, edit, reply) in [
        ("disabled", Some(disabled), None),
        ("unknown", Some(unknown), None),
        ("read rejected", None, Some(error(400, "invalid_request"))),
        ("not yet visible", None, Some(error(404, "not_found"))),
        ("read unavailable", None, Some(error(503, "unavailable"))),
    ] {
        let fixture = fixture().await;
        {
            let mut state = fixture.state.lock().unwrap();
            state.on_sandbox_read = edit;
            if let Some(reply) = reply {
                state.overrides.push_back(Override {
                    method: "GET".to_owned(),
                    path: format!("{CREATE_PATH}/{CREATED_ID}"),
                    reply,
                });
            }
        }
        let request = idle_request();
        let result = fixture.backend.create_sandbox(request.clone()).await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "boat"),
            "{case}: {result:?}"
        );
        {
            let mut state = fixture.state.lock().unwrap();
            state.sandboxes.get_mut(CREATED_ID).unwrap()["snapshots"] = json!(true);
        }
        let recovered = fixture
            .backend
            .recover_sandbox_create(request)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(recovered.provider_ref.as_str(), CREATED_ID, "{case}");
        assert_eq!(
            fixture
                .captured()
                .iter()
                .map(|call| call.method.as_str())
                .collect::<Vec<_>>(),
            ["POST", "GET", "GET"],
            "{case}"
        );
    }
}

#[tokio::test]
async fn idle_create_follow_up_checks_identity_without_requiring_the_original_ttl() {
    let cases: [(&str, SandboxEdit, bool); 5] = [
        ("size", |sandbox| sandbox["type"] = json!("large"), false),
        (
            "labels",
            |sandbox| {
                sandbox["labels"]["sandbox.profile"] = json!("different-profile");
            },
            false,
        ),
        (
            "monitoring",
            |sandbox| sandbox["monitoring"] = json!(true),
            false,
        ),
        ("TTL", |sandbox| sandbox["ttlSeconds"] = json!(1200), true),
        (
            "missing TTL",
            |sandbox| {
                sandbox.as_object_mut().unwrap().remove("ttlSeconds");
            },
            true,
        ),
    ];
    for (field, change, accepted) in cases {
        let fixture = fixture().await;
        fixture.state.lock().unwrap().on_sandbox_read = Some(change);

        let result = fixture.backend.create_sandbox(idle_request()).await;

        let calls = fixture.captured();
        assert_eq!(calls.len(), 2, "{field}");
        assert_eq!(
            (calls[0].method.as_str(), calls[0].path.as_str()),
            ("POST", CREATE_PATH)
        );
        assert_eq!(calls[1].method, "GET");
        assert_eq!(calls[1].path, format!("{CREATE_PATH}/{CREATED_ID}"));
        assert!(
            match &result {
                Ok(sandbox) => accepted && sandbox.provider_ref.as_str() == CREATED_ID,
                Err(Error::BackendUnavailable { backend_id }) => !accepted && backend_id == "boat",
                Err(_) => false,
            },
            "{field}: {result:?}"
        );
    }
}

#[tokio::test]
async fn create_rejects_inconsistent_snapshot_flags_before_dispatch() {
    let fixture = fixture().await;
    let control = fixture.control(Default::default());
    for (lifetime, snapshots, ttl_label) in [
        ("one_shot", true, Some("733")),
        ("idle_auto_pause", false, None),
        ("idle_auto_pause", false, Some("733")),
        ("idle_auto_pause", true, Some("733")),
        ("unknown", true, None),
    ] {
        let mut labels = BoatLabels::from([("sandbox.lifetime".to_owned(), lifetime.to_owned())]);
        if let Some(ttl) = ttl_label {
            labels.insert("sandbox.ttl".to_owned(), ttl.to_owned());
        }
        let result = control
            .create_sandbox(control_request(labels, snapshots))
            .await;
        assert!(
            matches!(result, Err(BoatAdapterError::CreateNotSent { ref source })
                if matches!(source.as_ref(), BoatAdapterError::InvalidRequest)),
            "{lifetime}, {snapshots}, {ttl_label:?}: {result:?}"
        );
        assert!(fixture.captured().is_empty());
    }
}

#[tokio::test]
async fn one_shot_control_create_dispatches_with_absent_or_unknown_lifetime() {
    for labels in [
        BoatLabels::default(),
        BoatLabels::from([("sandbox.lifetime".to_owned(), "unknown".to_owned())]),
    ] {
        let fixture = fixture().await;
        let result = fixture
            .control(Default::default())
            .create_sandbox(control_request(labels.clone(), false))
            .await;

        let calls = fixture.captured();
        assert_eq!(calls.len(), 1, "{labels:?}: {result:?}");
        assert_eq!(calls[0].method, "POST");
        assert_eq!(calls[0].path, CREATE_PATH);
        assert_eq!(calls[0].body["snapshots"], false);
        assert_eq!(calls[0].body["labels"], json!(labels));
        assert_eq!(result.unwrap().id, CREATED_ID);
    }
}

#[tokio::test]
async fn create_checks_snapshot_acknowledgments_against_both_lifetimes() {
    for (request, ttl, reported_snapshots, expected_calls, expected_id) in [
        (requests::create(), 21_600, json!(true), &["POST"][..], None),
        (idle_request(), IDLE_TTL, json!(false), &["POST"][..], None),
        (requests::create(), 21_600, Value::Null, &["POST"][..], None),
        (idle_request(), IDLE_TTL, Value::Null, &["POST"][..], None),
        (
            requests::create(),
            21_600,
            json!(false),
            &["POST"][..],
            Some(CREATED_ID),
        ),
        (
            idle_request(),
            IDLE_TTL,
            json!(true),
            &["POST", "GET"][..],
            Some(CREATED_ID),
        ),
    ] {
        let fixture = fixture().await;
        fixture.state.lock().unwrap().create_reply = Some(Reply::json(
            202,
            json!({"ok":true,"type":"sandbox.created","status":"ready","ttlSeconds":ttl,
                "sandbox":{"id":CREATED_ID,"state":"ready","snapshots":reported_snapshots}}),
        ));
        let result = fixture.backend.create_sandbox(request.clone()).await;
        assert_eq!(
            matches!(&result, Err(Error::BackendUnavailable { backend_id }) if backend_id == "boat"),
            expected_id.is_none(),
            "{result:?}"
        );
        assert_eq!(
            result
                .as_ref()
                .ok()
                .map(|sandbox| sandbox.provider_ref.as_str()),
            expected_id
        );
        assert_eq!(
            fixture
                .captured()
                .iter()
                .map(|call| call.method.as_str())
                .collect::<Vec<_>>(),
            expected_calls
        );
        assert_eq!(
            fixture
                .backend
                .recover_sandbox_create(request)
                .await
                .unwrap()
                .unwrap()
                .provider_ref
                .as_str(),
            CREATED_ID
        );
    }
}

fn control_request(labels: BoatLabels, snapshots: bool) -> BoatCreateSandbox {
    BoatCreateSandbox {
        machine_type: "default".to_owned(),
        ttl_seconds: IDLE_TTL,
        no_env: true,
        snapshots,
        monitoring: false,
        labels,
        from: None,
        operation: "fixture-operation".to_owned(),
    }
}

async fn fixture() -> Fixture {
    Fixture::start_with_conventions(
        BoatRuntimeConventions::default()
            .with_idle_timeout_seconds(IDLE_TTL)
            .unwrap(),
    )
    .await
}

fn idle_request() -> BackendCreateSandboxRequest {
    BackendCreateSandboxRequest {
        lifetime: SandboxLifetime::IdleAutoPause,
        ..requests::create()
    }
}
