//! Streaming HTTP fixture that selects its port inside the live sandbox.

use std::{io, str, time::Duration};

use futures_util::StreamExt;
use sandbox_interface::{
    BackendStreamProcessRequest, ProcessEventStream, ProcessStreamEvent, ProviderRef,
    SandboxProcesses,
};
use tokio::time::timeout;

use super::support::{LiveResult, LiveStage};

/// Exact body sent by the ingress workload.
pub(super) const BODY: &[u8] = b"instabox-live-ingress";
const SERVER: &str = r#"
from errno import EADDRINUSE
from http.server import BaseHTTPRequestHandler
from socketserver import TCPServer

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"instabox-live-ingress"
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

/// Waits for a bound port and returns the stream that keeps the workload running.
pub(super) async fn start_workload(
    backend: &dyn SandboxProcesses,
    sandbox: &ProviderRef,
) -> LiveResult<(ProcessEventStream, u16)> {
    let mut server = backend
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
    Ok((server, port))
}

async fn read_port(stream: &mut ProcessEventStream) -> LiveResult<u16> {
    let mut output = Vec::new();
    while let Some(event) = stream.next().await {
        match event {
            ProcessStreamEvent::Started { .. } | ProcessStreamEvent::Stderr(_) => {}
            ProcessStreamEvent::Stdout(bytes) => {
                output.extend(bytes);
                if output.ends_with(b"\n") {
                    let port = str::from_utf8(&output)
                        .stage("decode ingress port")?
                        .trim()
                        .parse()
                        .stage("read ingress port number")?;
                    if !(49152..=49215).contains(&port) {
                        return Err(io::Error::other(
                            "ingress workload did not bind a port in the test range",
                        ));
                    }
                    return Ok(port);
                }
            }
            ProcessStreamEvent::Exited { exit_code, .. } => {
                return Err(io::Error::other(format!(
                    "ingress workload exited before binding a port: {exit_code}"
                )));
            }
            ProcessStreamEvent::Outcome(outcome) => {
                return Err(io::Error::other(format!(
                    "ingress workload stopped before binding a port: {outcome:?}"
                )));
            }
        }
    }
    Err(io::Error::other(
        "ingress workload did not report a bound port",
    ))
}
