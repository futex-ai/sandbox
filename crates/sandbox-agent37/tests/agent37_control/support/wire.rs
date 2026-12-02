//! HTTP/1 request capture and deterministic response framing.

use std::{collections::BTreeMap, sync::Arc};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;

use super::API_KEY;

pub(crate) fn python_invocation(command: &str) -> Option<(String, Vec<String>)> {
    let (_, body) = command.split_once("'import base64;exec(base64.b64decode(\"")?;
    let (source, suffix) = body.split_once("\"))'")?;
    let source = String::from_utf8(STANDARD.decode(source).ok()?).ok()?;
    Some((source, shell_arguments(suffix)))
}

pub(super) fn shell_arguments(suffix: &str) -> Vec<String> {
    let mut input = suffix.trim_start();
    let mut args = Vec::new();
    while !input.is_empty() && !input.starts_with("&&") {
        let mut argument = String::new();
        while !input.is_empty() && !input.starts_with(' ') {
            if let Some(quoted) = input.strip_prefix('\'') {
                let (piece, remainder) = quoted.split_once('\'').unwrap();
                argument.push_str(piece);
                input = remainder;
            } else if let Some(remainder) = input.strip_prefix("\\'") {
                argument.push('\'');
                input = remainder;
            } else {
                let end = input.find(' ').unwrap_or(input.len());
                argument.push_str(&input[..end]);
                input = &input[end..];
            }
        }
        args.push(argument);
        input = input.trim_start();
    }
    args
}

#[derive(Clone, Debug)]
pub(crate) struct CapturedRequest {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: Value,
    pub(crate) raw_body: Vec<u8>,
}

#[derive(Clone)]
pub(crate) struct Reply {
    status: u16,
    body: Vec<u8>,
    headers: Vec<(&'static str, String)>,
    chunked: bool,
    stall: bool,
    close: Option<ConnectionClose>,
    wait: Option<Arc<Notify>>,
    disconnected: Option<Arc<Notify>>,
}

/// Ways to end the TLS exchange before sending an HTTP response.
#[derive(Clone, Copy)]
enum ConnectionClose {
    Drop,
    Shutdown,
}

impl Reply {
    pub(crate) fn json(status: u16, value: Value) -> Self {
        Self::raw(status, serde_json::to_vec(&value).unwrap())
    }

    pub(crate) fn raw(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            headers: Vec::new(),
            chunked: false,
            stall: false,
            close: None,
            wait: None,
            disconnected: None,
        }
    }

    pub(crate) fn error(status: u16, code: &str) -> Self {
        Self::json(
            status,
            json!({
                "error": {"code": code, "message": API_KEY, "detail": "/private-error-path"}
            }),
        )
    }

    pub(crate) fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub(crate) fn chunked(mut self) -> Self {
        self.chunked = true;
        self
    }

    pub(crate) fn stall(status: u16) -> Self {
        Self {
            stall: true,
            ..Self::raw(status, Vec::new())
        }
    }

    /// Shuts down TLS after capture, before writing a response.
    pub(crate) fn disconnect() -> Self {
        Self {
            close: Some(ConnectionClose::Shutdown),
            ..Self::raw(200, Vec::new())
        }
    }

    /// Drops the stream without sending a TLS close notification.
    pub(crate) fn close() -> Self {
        Self {
            close: Some(ConnectionClose::Drop),
            ..Self::raw(200, Vec::new())
        }
    }

    /// Delays the response until the supplied notification.
    pub(crate) fn after(mut self, wait: Option<Arc<Notify>>) -> Self {
        self.wait = wait;
        self
    }

    /// Signals when the client closes a gated exchange or finishes a complete reply.
    pub(crate) fn report_disconnect(mut self, signal: Option<Arc<Notify>>) -> Self {
        self.disconnected = signal;
        self
    }
}

pub(super) async fn read(stream: &mut (impl AsyncRead + Unpin)) -> CapturedRequest {
    let mut bytes = Vec::new();
    let header_end = loop {
        read_chunk(stream, &mut bytes).await;
        if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            break end + 4;
        }
    };
    let head = std::str::from_utf8(&bytes[..header_end]).unwrap();
    let mut lines = head.split("\r\n");
    let mut start = lines.next().unwrap().split(' ');
    let method = start.next().unwrap().to_owned();
    let path = start.next().unwrap().to_owned();
    let headers: BTreeMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .get("content-length")
        .map_or(0, |value| value.parse().unwrap());
    while bytes.len() < header_end + length {
        read_chunk(stream, &mut bytes).await;
    }
    let body = if length == 0 {
        Value::Null
    } else {
        serde_json::from_slice(&bytes[header_end..header_end + length]).unwrap()
    };
    CapturedRequest {
        method,
        path,
        headers,
        body,
        raw_body: bytes[header_end..header_end + length].to_vec(),
    }
}

async fn read_chunk(stream: &mut (impl AsyncRead + Unpin), bytes: &mut Vec<u8>) {
    let mut chunk = [0; 4096];
    let count = stream.read(&mut chunk).await.unwrap();
    assert!(count > 0, "request ended before expected bytes");
    bytes.extend_from_slice(&chunk[..count]);
}

/// Writes the scripted HTTP response or ends the connection as configured.
pub(super) async fn write(stream: &mut (impl AsyncRead + AsyncWrite + Unpin), reply: Reply) {
    if let Some(wait) = &reply.wait {
        if let Some(signal) = &reply.disconnected {
            let mut byte = [0];
            tokio::select! {
                biased;
                result = stream.read(&mut byte) => {
                    assert!(matches!(result, Ok(0) | Err(_)));
                    signal.notify_one();
                    return;
                }
                _ = wait.notified() => {}
            }
        } else {
            wait.notified().await;
        }
    }
    match reply.close {
        Some(ConnectionClose::Drop) => return,
        Some(ConnectionClose::Shutdown) => {
            let _ = stream.shutdown().await;
            return;
        }
        None => {}
    }
    let mut head = format!(
        "HTTP/1.1 {} Fixture\r\nContent-Type: application/json\r\nConnection: close\r\n",
        reply.status
    );
    if reply.chunked {
        head.push_str("Transfer-Encoding: chunked\r\n");
    } else {
        let len = reply.body.len() + usize::from(reply.stall);
        head.push_str(&format!("Content-Length: {len}\r\n"));
    }
    for (name, value) in reply.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    if stream.write_all(head.as_bytes()).await.is_err() {
        return;
    }
    if reply.chunked {
        for chunk in reply.body.chunks(64 * 1024) {
            let length = format!("{:x}\r\n", chunk.len());
            if stream.write_all(length.as_bytes()).await.is_err()
                || stream.write_all(chunk).await.is_err()
                || stream.write_all(b"\r\n").await.is_err()
            {
                return;
            }
        }
        let _ = stream.write_all(b"0\r\n\r\n").await;
    } else if stream.write_all(&reply.body).await.is_err() {
        return;
    }
    if stream.flush().await.is_err() {
        return;
    }
    if reply.stall {
        std::future::pending::<()>().await;
    }
    if reply.wait.is_none()
        && let Some(signal) = reply.disconnected
    {
        let result = stream.read(&mut [0]).await;
        assert!(matches!(result, Ok(0) | Err(_)));
        signal.notify_one();
    }
    let _ = stream.shutdown().await;
}
