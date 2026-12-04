//! Ingress publication and lease timing on a virtual clock over real TLS.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use sandbox_instabox::{
    InstaboxAdapterError, InstaboxSandboxBackend,
    control::client::ReqwestInstaboxControlApi,
    transport::{
        http::{InstaboxHttpResponse, InstaboxHttpTransport, ReqwestInstaboxHttpTransport},
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
        runtime::{InstaboxByteStream, InstaboxRuntimeTransport, RuntimeRequest},
        runtime_files::{ChunkDownload, StagedUpload},
    },
};
use sandbox_interface::{PortIngress, Result, SandboxPortIngress};
use tokio::{sync::Notify, task::JoinHandle};

use super::{
    ingress_support::{
        PORT, actions, active_lease, credential, path, posts, ready, request, stored, unavailable,
    },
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
    let fixture = ready().await;
    let hold = hold_fresh_listing(&fixture);
    let backend = fixture.backend();
    let _clock = ManualClock::pause();
    let pending = tokio::spawn(async move { backend.port_ingress(request(PORT)).await });
    hold.received.notified().await;
    tokio::time::advance(Duration::from_secs(31)).await;
    hold.resume.notify_one();
    unavailable(pending.await.unwrap());
    assert_eq!(posts(&fixture).len(), 0);
    assert_eq!(actions(&fixture), ["claim", "release"]);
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

fn observed(fixture: &Fixture) -> (InstaboxSandboxBackend, Arc<ObservedTransport>) {
    let transport = Arc::new(ObservedTransport {
        tls: fixture.transport(Default::default()),
        listings: AtomicUsize::new(0),
        exec_returned: Notify::new(),
    });
    let control = Arc::new(ReqwestInstaboxControlApi::with_transport(transport.clone()));
    let backend = InstaboxSandboxBackend::with_runtime_transport(
        fixture.config("fixture-key"),
        control,
        transport.clone(),
    );
    (backend, transport)
}

struct ObservedTransport {
    tls: ReqwestInstaboxHttpTransport,
    listings: AtomicUsize,
    exec_returned: Notify,
}

impl ObservedTransport {
    async fn claim_returned(&self, pending: &mut JoinHandle<Result<PortIngress>>) {
        tokio::select! {
            () = self.exec_returned.notified() => {},
            result = pending => panic!("ingress completed before another claim: {result:?}"),
        }
    }
}

#[async_trait]
impl InstaboxHttpTransport for ObservedTransport {
    async fn send(
        &self,
        request: InstaboxHttpRequest,
    ) -> std::result::Result<InstaboxHttpResponse, InstaboxAdapterError> {
        if request.method == InstaboxHttpMethod::Get
            && matches!(request.route, InstaboxRoute::MachinePorts(_))
        {
            self.listings.fetch_add(1, Ordering::Relaxed);
        }
        self.tls.send(request).await
    }
}

#[async_trait]
impl InstaboxRuntimeTransport for ObservedTransport {
    async fn exec(
        &self,
        request: RuntimeRequest,
        response_limit: usize,
    ) -> std::result::Result<Vec<u8>, InstaboxAdapterError> {
        let reply = self.tls.exec(request, response_limit).await;
        self.exec_returned.notify_one();
        reply
    }

    async fn stream(
        &self,
        request: RuntimeRequest,
    ) -> std::result::Result<InstaboxByteStream, InstaboxAdapterError> {
        self.tls.stream(request).await
    }

    async fn upload(&self, request: StagedUpload) -> std::result::Result<(), InstaboxAdapterError> {
        self.tls.upload(request).await
    }

    async fn download(
        &self,
        request: ChunkDownload,
    ) -> std::result::Result<Vec<u8>, InstaboxAdapterError> {
        self.tls.download(request).await
    }
}
