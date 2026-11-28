//! Production client construction around an isolated TLS fake provider.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use sandbox_boat::{
    BoatAdapterConfig, BoatProfile, BoatRuntimeConventions, BoatSandboxBackend,
    control::client::ReqwestBoatControlApi,
    runtime::{client::HttpsBoatRuntimeApi, configured::BoatTrustedRuntime},
    transport::{http::ReqwestBoatHttpTransport, settings::BoatHttpSettings},
};
use tokio::{
    net::TcpListener,
    task::{JoinHandle, JoinSet},
};
use tokio_rustls::TlsAcceptor;

use super::{routes, state::State, tls, wire};

pub struct Fixture {
    pub origin: String,
    pub ca: Vec<u8>,
    pub state: Arc<Mutex<State>>,
    pub backend: BoatSandboxBackend,
    task: JoinHandle<()>,
}

impl Fixture {
    pub async fn start() -> Self {
        Self::start_with_conventions(BoatRuntimeConventions::default()).await
    }

    pub async fn start_with_conventions(conventions: BoatRuntimeConventions) -> Self {
        let (listener, acceptor, ca) = tls::listener().await;
        Self::serve(listener, acceptor, ca, conventions, false)
    }

    pub(super) async fn start_with_native_roots(
        directory: &Path,
        conventions: BoatRuntimeConventions,
    ) -> Self {
        let (listener, acceptor, ca) = tls::listener_from(directory).await;
        Self::serve(listener, acceptor, ca, conventions, true)
    }

    fn serve(
        listener: TcpListener,
        acceptor: TlsAcceptor,
        ca: Vec<u8>,
        conventions: BoatRuntimeConventions,
        native_roots: bool,
    ) -> Self {
        let origin = format!(
            "https://127.0.0.1:{}",
            listener.local_addr().unwrap().port()
        );
        let state = Arc::new(Mutex::new(State::default()));
        let server_state = state.clone();
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    connection = listener.accept() => {
                        let (socket, _) = connection.unwrap();
                        let acceptor = acceptor.clone();
                        let state = server_state.clone();
                        connections.spawn(async move {
                            let Ok(mut stream) = acceptor.accept(socket).await else { return; };
                            let request = wire::read(&mut stream).await;
                            let reply = {
                                let mut state = state.lock().unwrap();
                                state.requests.push(request.clone());
                                routes::handle(&mut state, &request)
                            };
                            wire::write(&mut stream, reply).await;
                        });
                    }
                    result = connections.join_next(), if !connections.is_empty() => {
                        result.unwrap().unwrap();
                    }
                }
            }
        });
        let config = config(&origin).with_runtime_conventions(conventions);
        let backend = if native_roots {
            BoatSandboxBackend::new(config).unwrap()
        } else {
            let transport = Arc::new(
                ReqwestBoatHttpTransport::with_settings(
                    config.clone(),
                    BoatHttpSettings::default(),
                    Some(&ca),
                )
                .unwrap(),
            );
            let control = Arc::new(ReqwestBoatControlApi::with_transport(transport.clone()));
            BoatSandboxBackend::with_clients(
                config.clone(),
                control.clone(),
                Arc::new(BoatTrustedRuntime::new(
                    config,
                    control,
                    Arc::new(HttpsBoatRuntimeApi::new(transport)),
                )),
            )
        };
        Self {
            origin,
            ca,
            state,
            backend,
            task,
        }
    }

    pub fn control(&self, settings: BoatHttpSettings) -> ReqwestBoatControlApi {
        let transport =
            ReqwestBoatHttpTransport::with_settings(config(&self.origin), settings, Some(&self.ca))
                .unwrap();
        ReqwestBoatControlApi::with_transport(Arc::new(transport))
    }

    pub fn captured(&self) -> Vec<wire::CapturedRequest> {
        self.state.lock().unwrap().requests.clone()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn config(origin: &str) -> BoatAdapterConfig {
    BoatAdapterConfig::new(
        "boat",
        origin,
        "fixture-key",
        [(
            "general".to_owned(),
            BoatProfile {
                provider_size: "default".to_owned(),
                allow_public_egress: true,
                denied_destinations: Vec::new(),
            },
        )]
        .into(),
    )
    .unwrap()
    .with_organization("personal")
    .unwrap()
}
