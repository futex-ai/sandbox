//! Production clients pointed at a local fake provider.

use std::sync::{Arc, Mutex};

use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSize,
    control::client::ReqwestInstaboxControlApi,
    transport::{http::ReqwestInstaboxHttpTransport, settings::InstaboxHttpSettings},
};
use tokio::task::{JoinHandle, JoinSet};

use super::{
    routes,
    state::{Override, State},
    tls,
    wire::{self, CapturedRequest, Reply},
};

/// TLS server and isolated state for one test.
pub(crate) struct Fixture {
    pub(crate) origin: String,
    pub(crate) ca: Vec<u8>,
    state: Arc<Mutex<State>>,
    task: JoinHandle<()>,
}

impl Fixture {
    /// Starts a local listener that lives as long as the fixture.
    pub(crate) async fn start() -> Self {
        let (listener, acceptor, ca) = tls::listener().await;
        let origin = format!("https://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let server_state = Arc::clone(&state);
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    connection = listener.accept() => {
                        let (socket, _) = connection.unwrap();
                        let acceptor = acceptor.clone();
                        let state = Arc::clone(&server_state);
                        connections.spawn(async move {
                            let Ok(mut stream) = acceptor.accept(socket).await else { return; };
                            let Ok(Some(request)) = wire::read(&mut stream).await else { return; };
                            let reply = {
                                let mut state = state.lock().unwrap();
                                let reply = routes::handle(&mut state, &request);
                                state.requests.push(request);
                                reply
                            };
                            let _ = wire::write(&mut stream, reply).await;
                        });
                    }
                    result = connections.join_next(), if !connections.is_empty() => {
                        result.unwrap().unwrap();
                    }
                }
            }
        });
        Self {
            origin,
            ca,
            state,
            task,
        }
    }

    /// Builds the production transport with the fixture TLS root.
    pub(crate) fn transport(&self, settings: InstaboxHttpSettings) -> ReqwestInstaboxHttpTransport {
        ReqwestInstaboxHttpTransport::with_settings(
            self.config("fixture-key"),
            settings,
            Some(&self.ca),
        )
        .unwrap()
    }

    /// Builds the typed control client over the production transport.
    pub(crate) fn control(&self, settings: InstaboxHttpSettings) -> ReqwestInstaboxControlApi {
        ReqwestInstaboxControlApi::with_transport(Arc::new(self.transport(settings)))
    }

    /// Overrides the next reply for an exact method and request target.
    pub(crate) fn reply_once(&self, method: &str, path: &str, reply: Reply) {
        self.state.lock().unwrap().overrides.push_back(Override {
            method: method.to_owned(),
            path: path.to_owned(),
            reply,
        });
    }

    /// Retrieves the requests received by this listener.
    pub(crate) fn captured(&self) -> Vec<CapturedRequest> {
        self.state.lock().unwrap().requests.clone()
    }

    /// Selects this listener as the API origin for the given key.
    pub(crate) fn config(&self, key: &str) -> InstaboxAdapterConfig {
        config(key).with_api_origin(&self.origin).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Configuration with one valid profile and an explicit fixture template.
pub(crate) fn config(key: &str) -> InstaboxAdapterConfig {
    InstaboxAdapterConfig::new(
        "fixture-backend",
        key,
        [("general".to_owned(), profile())].into(),
        InstaboxRuntimeConventions::new("fixture-template").unwrap(),
    )
    .unwrap()
}

/// A valid open fixture profile.
pub(crate) fn profile() -> InstaboxProfile {
    InstaboxProfile {
        size: InstaboxSize::new(4, 8192).unwrap(),
        allow_public_egress: true,
        denied_destinations: Vec::new(),
    }
}
