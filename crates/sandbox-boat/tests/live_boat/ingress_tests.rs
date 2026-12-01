//! Live private ingress to a workload on a free, non-provider port.

use std::{io, str, time::Duration};

use futures_util::StreamExt;
use reqwest::{
    Client, Response, StatusCode,
    header::{COOKIE, HeaderValue},
    redirect::Policy,
};
use sandbox_interface::{
    BackendPortIngressRequest, BackendStreamProcessRequest, PortIngressCredentialKind,
    ProcessEventStream, ProcessStreamEvent, ResourceOwner, SandboxPortIngress, SandboxProcesses,
};
use tokio::time::{sleep, timeout};
use url::Url;
use uuid::Uuid;

use super::support::{LiveCase, LiveResult, LiveStage, run_live};

const BODY: &[u8] = b"boat-live-ingress";
const SERVER: &str = r#"
from errno import EADDRINUSE
from http.server import BaseHTTPRequestHandler
from socketserver import TCPServer

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"boat-live-ingress"
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass

def bind_server():
    for port in range(49152, 49216):
        try:
            return TCPServer(("0.0.0.0", port), Handler)
        except OSError as error:
            if error.errno != EADDRINUSE:
                raise
    raise RuntimeError("No free ingress test port")

with bind_server() as server:
    print(server.server_address[1], flush=True)
    server.serve_forever()
"#;

#[tokio::test]
#[ignore = "requires BOAT_API_KEY and incurs live provider usage"]
async fn live_boat_private_ingress_requires_cookie_and_reaches_workload() {
    run_live("Boat private port ingress", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4()), None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    let mut server = case
        .backend
        .stream_process(BackendStreamProcessRequest {
            sandbox_provider_ref: sandbox.clone(),
            command: "/usr/bin/python3".to_owned(),
            args: vec![
                "-I".to_owned(),
                "-S".to_owned(),
                "-c".to_owned(),
                SERVER.to_owned(),
            ],
            cwd: None,
            envs: Default::default(),
            stdout_limit: 64,
            stderr_limit: 1024,
            deadline: Duration::from_secs(180),
            idle_timeout: Duration::from_secs(180),
        })
        .await
        .stage("launch ingress workload")?;
    let port = timeout(Duration::from_secs(60), read_port(&mut server))
        .await
        .stage("wait for workload to bind a port")??;
    let ingress = case
        .backend
        .port_ingress(BackendPortIngressRequest {
            sandbox_provider_ref: sandbox,
            port,
        })
        .await
        .stage("resolve private port ingress")?;
    let url = Url::parse(ingress.upstream_url()).stage("parse private ingress endpoint")?;
    if url.scheme() != "https"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(io::Error::other(
            "Boat ingress must resolve an HTTPS endpoint with no embedded credential",
        ));
    }
    let credential = ingress
        .credential()
        .ok_or_else(|| io::Error::other("Boat omitted the private ingress cookie"))?;
    if credential.kind() != PortIngressCredentialKind::Cookie || credential.name() != "_port_auth" {
        return Err(io::Error::other(
            "Boat ingress did not provide the _port_auth cookie credential",
        ));
    }
    let mut cookie =
        HeaderValue::from_str(&format!("{}={}", credential.name(), credential.value()))
            .stage("encode Boat ingress cookie")?;
    cookie.set_sensitive(true);
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .stage("build ingress HTTPS client")?;

    let response = request_with_cookie(&client, &url, cookie).await?;
    let status = response.status();
    if status != StatusCode::OK {
        return Err(io::Error::other(format!(
            "GET with Boat ingress cookie: HTTP {status}, expected 200"
        )));
    }
    let body = response
        .bytes()
        .await
        .map_err(reqwest::Error::without_url)
        .stage("read authenticated ingress response")?;
    if body.as_ref() != BODY {
        return Err(io::Error::other(
            "Boat authenticated ingress did not return the workload response",
        ));
    }
    let status = client
        .get(url)
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .stage("GET without Boat ingress cookie")?
        .status();
    if status != StatusCode::NOT_FOUND {
        return Err(io::Error::other(format!(
            "GET without Boat ingress cookie: HTTP {status}, expected 404"
        )));
    }
    eprintln!(
        "Boat ingress: GET with cookie returned 200 with the workload body. GET without cookie returned 404."
    );
    Ok(())
}

async fn read_port(stream: &mut ProcessEventStream) -> LiveResult<u16> {
    let mut output = Vec::new();
    while let Some(event) = stream.next().await {
        match event {
            ProcessStreamEvent::Started { .. } => {}
            ProcessStreamEvent::Stdout(bytes) => {
                output.extend(bytes);
                if output.ends_with(b"\n") {
                    let port = str::from_utf8(&output)
                        .stage("decode ingress port")?
                        .trim()
                        .parse()
                        .stage("read ingress port number")?;
                    if port < 49152 {
                        return Err(io::Error::other(
                            "Boat ingress workload did not bind a dynamic port",
                        ));
                    }
                    return Ok(port);
                }
            }
            ProcessStreamEvent::Exited { exit_code, .. } => {
                return Err(io::Error::other(format!(
                    "Boat ingress workload exited before binding a port: {exit_code}"
                )));
            }
            ProcessStreamEvent::Outcome(outcome) => {
                return Err(io::Error::other(format!(
                    "Boat ingress workload stopped before binding a port: {outcome:?}"
                )));
            }
            ProcessStreamEvent::Stderr(_) => {}
        }
    }
    Err(io::Error::other(
        "Boat ingress workload did not report a bound port",
    ))
}

async fn request_with_cookie(
    client: &Client,
    url: &Url,
    cookie: HeaderValue,
) -> LiveResult<Response> {
    timeout(Duration::from_secs(30), async {
        loop {
            let response = client
                .get(url.clone())
                .header(COOKIE, cookie.clone())
                .send()
                .await
                .map_err(reqwest::Error::without_url)
                .stage("GET with Boat ingress cookie")?;
            match response.status() {
                StatusCode::BAD_GATEWAY
                | StatusCode::SERVICE_UNAVAILABLE
                | StatusCode::GATEWAY_TIMEOUT => {
                    eprintln!(
                        "GET with Boat ingress cookie: HTTP {}",
                        response.status().as_u16()
                    );
                    sleep(Duration::from_secs(1)).await;
                }
                _ => return Ok(response),
            }
        }
    })
    .await
    .stage("wait for Boat ingress proxy to reach the workload")?
}
