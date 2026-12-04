//! Observe or hold completed TLS replies for ingress timing tests.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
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
use sandbox_interface::{PortIngress, Result};
use tokio::{sync::Notify, task::JoinHandle};

use super::support::{fixture::Fixture, wire::ReplyHold};

/// Reply that a timing case can hold after transport completes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DelayedReply {
    /// The first token-store exec.
    Claim,
    /// The second port listing.
    ListingUnderLease,
    /// The first port POST, which returns no token in this case.
    PlainPublish,
}

/// Builds the backend with transport observations and no held reply.
pub(super) fn observed(fixture: &Fixture) -> (InstaboxSandboxBackend, Arc<ObservedTransport>) {
    observed_with_hold(fixture, None)
}

/// Builds the backend with an optional one-time hold after a TLS reply.
pub(super) fn observed_with_hold(
    fixture: &Fixture,
    hold: Option<(DelayedReply, ReplyHold)>,
) -> (InstaboxSandboxBackend, Arc<ObservedTransport>) {
    let transport = Arc::new(ObservedTransport {
        tls: fixture.transport(Default::default()),
        listings: AtomicUsize::new(0),
        exec_returned: Notify::new(),
        hold: Mutex::new(hold),
    });
    let control = Arc::new(ReqwestInstaboxControlApi::with_transport(transport.clone()));
    let backend = InstaboxSandboxBackend::with_runtime_transport(
        fixture.config("fixture-key"),
        control,
        transport.clone(),
    );
    (backend, transport)
}

/// The fixture's control and runtime transports with timing observations.
pub(super) struct ObservedTransport {
    tls: ReqwestInstaboxHttpTransport,
    /// Port listings dispatched through the transport.
    pub(super) listings: AtomicUsize,
    /// Completion signal for a token-store exec.
    pub(super) exec_returned: Notify,
    hold: Mutex<Option<(DelayedReply, ReplyHold)>>,
}

impl ObservedTransport {
    /// Waits until the claim reply reaches the adapter.
    pub(super) async fn claim_returned(&self, pending: &mut JoinHandle<Result<PortIngress>>) {
        tokio::select! {
            () = self.exec_returned.notified() => {},
            result = pending => panic!("ingress completed before another claim: {result:?}"),
        }
    }

    async fn hold_reply(&self, reply: DelayedReply) {
        let hold = {
            let mut hold = self.hold.lock().unwrap();
            match hold.as_ref() {
                Some((expected, _)) if *expected == reply => hold.take(),
                _ => None,
            }
        };
        if let Some((_, hold)) = hold {
            hold.received.notify_one();
            hold.resume.notified().await;
        }
    }
}

#[async_trait]
impl InstaboxHttpTransport for ObservedTransport {
    async fn send(
        &self,
        request: InstaboxHttpRequest,
    ) -> std::result::Result<InstaboxHttpResponse, InstaboxAdapterError> {
        let delayed = match (&request.route, request.method) {
            (InstaboxRoute::MachinePorts(_), InstaboxHttpMethod::Get) => {
                let index = self.listings.fetch_add(1, Ordering::Relaxed);
                (index == 1).then_some(DelayedReply::ListingUnderLease)
            }
            (InstaboxRoute::MachinePorts(_), InstaboxHttpMethod::Post) => {
                Some(DelayedReply::PlainPublish)
            }
            _ => None,
        };
        let reply = self.tls.send(request).await;
        if let Some(delayed) = delayed {
            self.hold_reply(delayed).await;
        }
        reply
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
        self.hold_reply(DelayedReply::Claim).await;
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
