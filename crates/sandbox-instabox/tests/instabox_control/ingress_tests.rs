//! Private port publication, reuse, and reconciliation over the TLS control API.

use std::sync::Arc;

use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    control::api::InstaboxControlApi,
};
use sandbox_interface::{
    PortIngressCredentialKind, SandboxLifetime, SandboxPortIngress, exercise_port_ingress,
};
use serde_json::json;

use super::{
    ingress_support::{PORT, actions, credential, path, posts, ready, request, stored},
    support::{
        fixture::{Fixture, profile},
        port_tokens::Record,
        state::MACHINE_ID,
        wire::Reply,
    },
};

#[tokio::test]
async fn ingress_shared_probe_leaves_no_machine() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let result = exercise_port_ingress(
        &backend,
        &backend,
        "general",
        SandboxLifetime::IdleAutoPause,
    )
    .await;
    assert!(matches!(result, Ok(())), "{result:?}");
    assert_eq!(fixture.machine_count(), 0);
}

#[tokio::test]
async fn ingress_uses_configured_host_and_reuses_stored_credential() {
    let fixture = ready().await;
    let conventions = InstaboxRuntimeConventions::new("fixture-template")
        .unwrap()
        .with_routing_domain("ingress.example.test")
        .unwrap();
    fixture
        .runtime(|runtime| runtime.ports.routing_domain = conventions.routing_domain().to_owned());
    let mut machine = fixture.machine(MACHINE_ID);
    machine["guestUser"] = json!("fixture-user");
    fixture.put_machine(machine);
    let config = InstaboxAdapterConfig::new(
        "fixture-backend",
        "fixture-key",
        [("general".to_owned(), profile())].into(),
        conventions,
    )
    .unwrap()
    .with_api_origin(&fixture.origin)
    .unwrap();
    let backend = InstaboxSandboxBackend::with_runtime_transport(
        config,
        Arc::new(fixture.control(Default::default())),
        Arc::new(fixture.transport(Default::default())),
    );
    let first = backend.port_ingress(request(PORT)).await.unwrap();
    let second = backend.port_ingress(request(PORT)).await.unwrap();
    assert_eq!(first, second);
    assert_eq!(
        first.upstream_url(),
        "https://4173-abcdefghijklmnopqrstuvwxyz.ingress.example.test/"
    );
    let auth = first.credential().unwrap();
    assert_eq!(auth.kind(), PortIngressCredentialKind::Cookie);
    assert_eq!(auth.name(), "__Host-instabox_port_auth");
    assert_eq!(auth.value(), "ibp_fixture-1");
    assert_eq!(
        posts(&fixture),
        [json!({"port": 4173, "access": "private"})]
    );
    assert_eq!(actions(&fixture), ["claim", "store", "claim"]);
}

#[tokio::test]
async fn ingress_rotates_a_private_publication_with_a_stale_or_missing_record() {
    for existing in [None, Some("pv-old")] {
        let fixture = ready().await;
        fixture.runtime(|runtime| {
            let ports = &mut runtime.ports;
            ports.install(MACHINE_ID, PORT, "pv-listed", "private");
            ports.tokens.records.insert(
                (MACHINE_ID.to_owned(), PORT),
                Record {
                    stored: existing.map(|id| stored(id, "ibp_previous")),
                    lease: None,
                },
            );
        });
        let ingress = fixture.backend().port_ingress(request(PORT)).await.unwrap();
        assert_eq!(credential(&ingress), "ibp_fixture-1", "record {existing:?}");
        assert_eq!(
            posts(&fixture),
            [json!({"port": 4173, "access": "private", "rotateToken": true})]
        );
    }
}

#[tokio::test]
async fn ingress_rotates_after_a_plain_publish_returns_no_token() {
    let fixture = ready().await;
    let response = fixture.runtime(|runtime| {
        runtime
            .ports
            .entry(MACHINE_ID, PORT, "pv-fixture-1", "private")
    });
    fixture.replace_post_reply(&path(), Reply::json(200, response));
    let ingress = fixture.backend().port_ingress(request(PORT)).await.unwrap();
    assert_eq!(credential(&ingress), "ibp_fixture-2");
    assert_eq!(
        posts(&fixture),
        [
            json!({"port": 4173, "access": "private"}),
            json!({"port": 4173, "access": "private", "rotateToken": true}),
        ]
    );
}

#[tokio::test]
async fn ingress_uses_a_record_confirmed_by_the_fresh_listing() {
    let fixture = ready().await;
    let stale = fixture.runtime(|runtime| {
        let ports = &mut runtime.ports;
        ports.install(MACHINE_ID, PORT, "pv-current", "private");
        ports.tokens.records.insert(
            (MACHINE_ID.to_owned(), PORT),
            Record {
                stored: Some(stored("pv-current", "ibp_current")),
                lease: None,
            },
        );
        ports.entry(MACHINE_ID, PORT, "pv-stale", "private")
    });
    fixture.reply_once(
        "GET",
        &path(),
        Reply::json(200, json!({"enabled": true, "ports": [stale]})),
    );
    let ingress = fixture.backend().port_ingress(request(PORT)).await.unwrap();
    assert_eq!(credential(&ingress), "ibp_current");
    assert_eq!(posts(&fixture).len(), 0);
    assert_eq!(actions(&fixture), ["claim", "claim"]);
}

#[tokio::test]
async fn ingress_rejects_a_cached_token_after_the_publication_changes() {
    let fixture = ready().await;
    let stale = fixture.runtime(|runtime| {
        let ports = &mut runtime.ports;
        ports.install(MACHINE_ID, PORT, "pv-new", "private");
        ports.tokens.records.insert(
            (MACHINE_ID.to_owned(), PORT),
            Record {
                stored: Some(stored("pv-old", "ibp_old")),
                lease: None,
            },
        );
        ports.entry(MACHINE_ID, PORT, "pv-old", "private")
    });
    fixture.reply_once(
        "GET",
        &path(),
        Reply::json(200, json!({"enabled": true, "ports": [stale]})),
    );
    let ingress = fixture.backend().port_ingress(request(PORT)).await.unwrap();
    assert_eq!(credential(&ingress), "ibp_fixture-1");
    assert_eq!(
        posts(&fixture),
        [json!({"port": 4173, "access": "private", "rotateToken": true})]
    );
    assert_eq!(actions(&fixture), ["claim", "claim", "store"]);
}

#[tokio::test]
async fn ingress_rejects_a_cached_token_read_under_the_lease_after_rotation() {
    let fixture = ready().await;
    let earlier = fixture.runtime(|runtime| {
        let ports = &mut runtime.ports;
        ports.install(MACHINE_ID, PORT, "pv-rotated", "private");
        ports.tokens.records.insert(
            (MACHINE_ID.to_owned(), PORT),
            Record {
                stored: Some(stored("pv-recorded", "ibp_recorded")),
                lease: None,
            },
        );
        [
            ports.entry(MACHINE_ID, PORT, "pv-stale", "private"),
            ports.entry(MACHINE_ID, PORT, "pv-recorded", "private"),
        ]
    });
    for entry in earlier {
        fixture.reply_once(
            "GET",
            &path(),
            Reply::json(200, json!({"enabled": true, "ports": [entry]})),
        );
    }
    let ingress = fixture.backend().port_ingress(request(PORT)).await.unwrap();
    assert_eq!(credential(&ingress), "ibp_fixture-1");
    assert_eq!(
        posts(&fixture),
        [json!({"port": 4173, "access": "private", "rotateToken": true})]
    );
    assert_eq!(actions(&fixture), ["claim", "claim", "claim", "store"]);
}

#[tokio::test]
async fn ingress_reads_the_winning_record_after_a_lost_store() {
    let fixture = ready().await;
    fixture.runtime(|runtime| {
        runtime.ports.tokens.winner_on_store = Some(stored("pv-winner", "ibp_winner"))
    });
    let ingress = fixture.backend().port_ingress(request(PORT)).await.unwrap();
    assert_eq!(credential(&ingress), "ibp_winner");
    assert_eq!(
        posts(&fixture),
        [json!({"port": 4173, "access": "private"})]
    );
    assert_eq!(actions(&fixture), ["claim", "store", "claim"]);
}

#[tokio::test]
async fn ingress_debug_redacts_the_provider_token_and_both_urls() {
    let fixture = ready().await;
    let publication = fixture
        .control(Default::default())
        .publish_port(MACHINE_ID, PORT, false)
        .await
        .unwrap();
    assert_eq!(publication.token.as_deref(), Some("ibp_fixture-1"));
    assert_eq!(
        format!("{publication:?}"),
        "PortPublication { port: 4173, access: Private, protocol: None, has_token: true }"
    );
    let list = fixture
        .control(Default::default())
        .list_ports(MACHINE_ID)
        .await
        .unwrap();
    assert_eq!(
        format!("{list:?}"),
        "PortList { enabled: true, port_count: 1 }"
    );
    let ingress = fixture.backend().port_ingress(request(PORT)).await.unwrap();
    assert_eq!(credential(&ingress), "ibp_fixture-2");
    assert_eq!(
        format!("{ingress:?}"),
        "PortIngress { upstream_url: \"[redacted]\", credential: Some(PortIngressCredential { kind: Cookie, name: \"__Host-instabox_port_auth\", value: \"[redacted]\" }) }"
    );
}
