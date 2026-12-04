//! Ingress publication and lease timing on a virtual clock over real TLS.

use std::{sync::atomic::Ordering, time::Duration};

use sandbox_interface::{Error, SandboxPortIngress};
use serde_json::json;

use super::{
    ingress_support::{
        PORT, actions, active_lease, credential, path, posts, ready, request, stored, unavailable,
    },
    ingress_timing_transport::{DelayedReply, observed, observed_with_hold},
    runtime_timing_tests::ManualClock,
    support::{
        fixture::Fixture,
        port_tokens::Record,
        state::MACHINE_ID,
        wire::{Body, Reply, ReplyHold},
    },
};

#[tokio::test]
async fn ingress_waits_for_a_foreign_lease_then_reads_its_record() {
    let fixture = ready().await;
    active_lease(&fixture);
    fixture.runtime(|runtime| {
        let ports = &mut runtime.ports;
        ports.install(MACHINE_ID, PORT, "pv-before", "private");
        ports
            .tokens
            .records
            .get_mut(&(MACHINE_ID.to_owned(), PORT))
            .unwrap()
            .stored = Some(stored("pv-before", "ibp_before"));
    });
    let (backend, transport) = observed(&fixture);
    let _clock = ManualClock::pause();
    let mut pending = tokio::spawn(async move { backend.port_ingress(request(PORT)).await });
    transport.claim_returned(&mut pending).await;
    tokio::time::advance(Duration::from_millis(999)).await;
    assert_eq!(transport.listings.load(Ordering::Relaxed), 1);
    assert!(!pending.is_finished());

    fixture.runtime(|runtime| {
        let ports = &mut runtime.ports;
        ports.install(MACHINE_ID, PORT, "pv-other", "private");
        ports.tokens.records.insert(
            (MACHINE_ID.to_owned(), PORT),
            Record {
                stored: Some(stored("pv-other", "ibp_other")),
                lease: None,
            },
        );
    });
    tokio::time::advance(Duration::from_millis(2)).await;
    let ingress = pending.await.unwrap().unwrap();
    assert_eq!(credential(&ingress), "ibp_other");
    assert_eq!(transport.listings.load(Ordering::Relaxed), 3);
    assert_eq!(posts(&fixture).len(), 0);
}

#[tokio::test]
async fn ingress_foreign_lease_can_outlast_the_call_budget() {
    let fixture = ready().await;
    active_lease(&fixture);
    let (backend, transport) = observed(&fixture);
    let _clock = ManualClock::pause();
    let mut pending = tokio::spawn(async move { backend.port_ingress(request(PORT)).await });
    transport.claim_returned(&mut pending).await;
    tokio::time::advance(Duration::from_secs(59)).await;
    transport.claim_returned(&mut pending).await;
    assert!(!pending.is_finished());
    tokio::time::advance(Duration::from_millis(1001)).await;
    let result = tokio::select! {
        result = &mut pending => Some(result),
        () = transport.exec_returned.notified() => None,
    };
    assert!(result.is_some(), "claim dispatched after the call budget");
    unavailable(result.unwrap().unwrap());
    assert_eq!(posts(&fixture).len(), 0);
    assert_eq!(actions(&fixture), ["claim", "claim"]);
}

#[tokio::test]
async fn ingress_does_not_publish_after_its_lease_window() {
    for (delay, expected_posts) in [
        (DelayedReply::Claim, vec![]),
        (DelayedReply::ListingUnderLease, vec![]),
        (
            DelayedReply::PlainPublish,
            vec![json!({"port": 4173, "access": "private"})],
        ),
    ] {
        let fixture = ready().await;
        if delay == DelayedReply::PlainPublish {
            let publication = fixture.runtime(|runtime| {
                runtime
                    .ports
                    .entry(MACHINE_ID, PORT, "pv-fixture-1", "private")
            });
            fixture.replace_post_reply(&path(), Reply::json(200, publication));
        }
        let hold = ReplyHold::default();
        let (backend, _) = observed_with_hold(&fixture, Some((delay, hold.clone())));
        let _clock = ManualClock::pause();
        let mut pending = tokio::spawn(async move { backend.port_ingress(request(PORT)).await });
        let held = tokio::select! {
            () = hold.received.notified() => true,
            _ = &mut pending => false,
        };
        assert!(
            held,
            "{delay:?}: ingress finished before the reply was held"
        );
        tokio::time::advance(Duration::from_secs(31)).await;
        assert!(!pending.is_finished(), "{delay:?}: reply escaped the hold");
        hold.resume.notify_one();
        let outcome = pending.await.unwrap();
        assert!(
            matches!(outcome, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{delay:?}: {outcome:?}"
        );
        assert_eq!(actions(&fixture), ["claim", "release"], "{delay:?}");
        assert_eq!(posts(&fixture), expected_posts, "{delay:?}");
    }
}

#[tokio::test]
async fn ingress_releases_an_owned_lease_after_the_call_budget() {
    let fixture = ready().await;
    let hold = hold_fresh_listing(&fixture);
    let backend = fixture.backend();
    let _clock = ManualClock::pause();
    let pending = tokio::spawn(async move { backend.port_ingress(request(PORT)).await });
    hold.received.notified().await;
    tokio::time::advance(Duration::from_secs(61)).await;
    unavailable(pending.await.unwrap());
    assert_eq!(posts(&fixture).len(), 0);
    assert_eq!(actions(&fixture), ["claim", "release"]);
    assert_eq!(
        fixture.runtime(|runtime| runtime.ports.tokens.records.len()),
        0
    );
    let exec = fixture
        .captured()
        .into_iter()
        .rfind(|call| call.path.ends_with("/exec"))
        .unwrap();
    assert_eq!(exec.body["timeoutSeconds"], 2);
}

fn hold_fresh_listing(fixture: &Fixture) -> ReplyHold {
    let body = br#"{"enabled":true,"ports":[]}"#.to_vec();
    fixture.reply_once(
        "GET",
        &path(),
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::Fixed(body.clone()),
        },
    );
    let hold = ReplyHold::default();
    fixture.reply_once(
        "GET",
        &path(),
        Reply {
            status: 200,
            headers: Vec::new(),
            body: Body::HeadHeld {
                bytes: body,
                hold: hold.clone(),
            },
        },
    );
    hold
}
