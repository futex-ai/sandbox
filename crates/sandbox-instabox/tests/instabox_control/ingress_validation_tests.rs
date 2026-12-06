//! Ingress request fences and provider reply failures over the real TLS client.

use std::sync::Arc;

use sandbox_instabox::InstaboxSandboxBackend;
use sandbox_interface::{Error, ResourceKind, SandboxPortIngress, SandboxState};
use serde_json::{Value, json};

use super::{
    ingress_support::{PORT, actions, path, posts, ready, request, unavailable},
    support::{
        fixture::Fixture,
        one_shot::report_lifetime,
        state::{MACHINE_ID, provider_error},
        wire::Reply,
    },
};

#[tokio::test]
async fn ingress_refused_ports_do_not_read_the_machine() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    for port in [0, 1, 80, 1023, 5901, 6768] {
        let result = backend.port_ingress(request(port)).await;
        assert!(
            matches!(result, Err(Error::InvalidPort)),
            "port {port}: {result:?}"
        );
    }
    assert_eq!(fixture.captured().len(), 0);
}

#[tokio::test]
async fn ingress_one_shot_and_unknown_machines_never_reach_port_or_exec_routes() {
    for lifetime in ["one_shot", "unknown"] {
        let fixture = ready().await;
        let mut machine = fixture.machine(MACHINE_ID);
        machine["metadata"]["sandbox.lifetime"] = json!(lifetime);
        machine["metadata"]["sandbox.ttl"] = json!("60");
        report_lifetime(&mut machine);
        fixture.put_machine(machine);
        unavailable(fixture.backend().port_ingress(request(PORT)).await);
        assert_machine_read_only(&fixture);
    }
}

#[tokio::test]
async fn ingress_incomplete_one_shot_preserves_the_runtime_state_error() {
    let fixture = ready().await;
    let mut machine = fixture.machine(MACHINE_ID);
    machine["metadata"]["sandbox.lifetime"] = json!("one_shot");
    fixture.put_machine(machine);
    let result = fixture.backend().port_ingress(request(PORT)).await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Failed
            })
        ),
        "{result:?}"
    );
    assert_machine_read_only(&fixture);
}

#[tokio::test]
async fn ingress_without_runtime_transport_stops_before_listing() {
    let fixture = ready().await;
    let backend = InstaboxSandboxBackend::with_clients(
        fixture.config("fixture-key"),
        Arc::new(fixture.control(Default::default())),
    );
    unavailable(backend.port_ingress(request(PORT)).await);
    assert_machine_read_only(&fixture);
}

#[tokio::test]
async fn ingress_disabled_listing_stops_before_exec() {
    let fixture = ready().await;
    fixture.runtime(|runtime| runtime.ports.enabled = false);
    unavailable(fixture.backend().port_ingress(request(PORT)).await);
    assert_eq!(actions(&fixture).len(), 0);
    assert_eq!(fixture.captured().len(), 2);
}

#[tokio::test]
async fn ingress_listed_tcp_port_is_invalid_before_exec() {
    let fixture = ready().await;
    fixture.runtime(|runtime| {
        let ports = &mut runtime.ports;
        ports.install(MACHINE_ID, PORT, "pv-tcp", "public");
        ports
            .publications
            .get_mut(&(MACHINE_ID.to_owned(), PORT))
            .unwrap()["protocol"] = json!("tcp");
    });
    let result = fixture.backend().port_ingress(request(PORT)).await;
    assert!(matches!(result, Err(Error::InvalidPort)), "{result:?}");
    assert_eq!(actions(&fixture).len(), 0);
}

#[tokio::test]
async fn ingress_invalid_duplicate_or_foreign_listing_fails_before_exec() {
    let fixture = ready().await;
    let entry = fixture.runtime(|runtime| {
        runtime
            .ports
            .entry(MACHINE_ID, PORT, "pv-listed", "private")
    });
    for entries in [
        vec![entry.clone(), entry.clone()],
        vec![changed(&entry, "id", json!("pv/invalid"))],
        vec![changed(
            &entry,
            "url",
            json!("https://foreign.example.test/"),
        )],
        vec![
            entry.clone(),
            json!({"id": "pv-foreign", "machineId": "m_other", "port": 4174, "url": "https://foreign.example.test/", "access": "private"}),
        ],
    ] {
        fixture.reply_once(
            "GET",
            &path(),
            Reply::json(200, json!({"enabled": true, "ports": entries})),
        );
        unavailable(fixture.backend().port_ingress(request(PORT)).await);
        assert_eq!(actions(&fixture).len(), 0);
        assert_eq!(posts(&fixture).len(), 0);
    }
}

#[tokio::test]
async fn ingress_unconfirmed_publish_url_releases_without_storing() {
    for url in [
        "https://foreign.example.test/",
        "http://4173-abcdefghijklmnopqrstuvwxyz.instabox.tech/",
        "https://@4173-abcdefghijklmnopqrstuvwxyz.instabox.tech/",
        "https://4173-abcdefghijklmnopqrstuvwxyz.instabox.tech:443/",
        "https://4173-abcdefghijklmnopqrstuvwxyz.instabox.tech/extra",
        "https://4173-abcdefghijklmnopqrstuvwxyz.instabox.tech/?token=fixture",
        "https://4173-abcdefghijklmnopqrstuvwxyz.instabox.tech/#fragment",
    ] {
        let fixture = ready().await;
        let mut entry = publication(&fixture);
        entry["url"] = json!(url);
        fixture.replace_post_reply(&path(), Reply::json(201, entry));
        unavailable(fixture.backend().port_ingress(request(PORT)).await);
        assert_released(&fixture);
    }
}

#[tokio::test]
async fn ingress_invalid_rotate_reply_releases_without_storing() {
    for (key, value) in [
        ("machineId", json!("m_other")),
        ("port", json!(4174)),
        ("access", json!("public")),
        ("protocol", json!("tcp")),
        ("id", json!("../wrong")),
        ("token", Value::Null),
        ("token", json!("ibpv_agent")),
        ("token", json!("ibp_bad;cookie")),
    ] {
        let fixture = ready().await;
        fixture.runtime(|runtime| runtime.ports.install(MACHINE_ID, PORT, "pv-old", "private"));
        let entry = changed(&publication(&fixture), key, value);
        fixture.replace_post_reply(&path(), Reply::json(200, entry));
        unavailable(fixture.backend().port_ingress(request(PORT)).await);
        assert_released(&fixture);
        assert_eq!(
            posts(&fixture),
            [json!({"port": 4173, "access": "private", "rotateToken": true})]
        );
    }
}

#[tokio::test]
async fn ingress_publish_400_is_invalid_port_and_releases_the_lease() {
    let fixture = ready().await;
    fixture.reply_once(
        "POST",
        &path(),
        provider_error(400, "bad_request", false, None, None),
    );
    let result = fixture.backend().port_ingress(request(PORT)).await;
    assert!(matches!(result, Err(Error::InvalidPort)), "{result:?}");
    assert_released(&fixture);
}

#[tokio::test]
async fn ingress_404_from_either_port_route_is_sandbox_not_found() {
    for method in ["GET", "POST"] {
        let fixture = ready().await;
        fixture.reply_once(
            method,
            &path(),
            provider_error(404, "not_found", false, None, None),
        );
        let result = fixture.backend().port_ingress(request(PORT)).await;
        assert!(
            matches!(
                result,
                Err(Error::NotFound {
                    resource: ResourceKind::Sandbox
                })
            ),
            "{method}: {result:?}"
        );
    }
}

#[tokio::test]
async fn ingress_helper_failures_keep_execution_and_reply_errors_distinct() {
    for (changes, expected) in [
        (json!({"exitCode": 49}), "internal"),
        (json!({"stdout": "{\"state\":\"acquired\"}"}), "internal"),
        (json!({"timedOut": true}), "unavailable"),
        (json!({"signal": "SIGKILL"}), "unavailable"),
        (json!({"truncated": true}), "unavailable"),
    ] {
        let fixture = ready().await;
        let mut output = json!({"exitCode": 0, "stdout": "{\"state\":\"acquired\",\"publication\":null}",
                               "stderr": "", "timedOut": false, "truncated": false});
        output
            .as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        fixture.replace_post_reply(
            &format!("/v1/machines/{MACHINE_ID}/exec"),
            Reply::json(200, output),
        );
        let result = fixture.backend().port_ingress(request(PORT)).await;
        let actual = match &result {
            Err(Error::Internal(_)) => "internal",
            Err(Error::BackendUnavailable { backend_id }) if backend_id == "fixture-backend" => {
                "unavailable"
            }
            _ => "unexpected",
        };
        assert_eq!(actual, expected, "{changes}: {result:?}");
        assert_released(&fixture);
        assert_eq!(posts(&fixture).len(), 0);
    }
}

fn publication(fixture: &Fixture) -> Value {
    let entry = fixture.runtime(|runtime| {
        runtime
            .ports
            .entry(MACHINE_ID, PORT, "pv-fixture-1", "private")
    });
    changed(&entry, "token", json!("ibp_fixture-1"))
}

fn changed(entry: &Value, field: &str, value: Value) -> Value {
    let mut entry = entry.clone();
    entry[field] = value;
    entry
}

fn assert_released(fixture: &Fixture) {
    assert_eq!(actions(fixture), ["claim", "release"]);
    assert_eq!(
        fixture.runtime(|runtime| runtime.ports.tokens.records.len()),
        0
    );
}

fn assert_machine_read_only(fixture: &Fixture) {
    let captured: Vec<_> = fixture
        .captured()
        .into_iter()
        .map(|call| (call.method, call.path))
        .collect();
    assert_eq!(
        captured,
        [(
            "GET".to_owned(),
            "/v1/machines/m_abcdefghijklmnopqrstuvwxyz".to_owned()
        )]
    );
}
