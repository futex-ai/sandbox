//! Minimal HTTP/1 framing for the fake control API.

use std::{collections::BTreeMap, fmt::Write, future, io, sync::Arc};

use serde_json::Value;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::Notify,
};

/// Exact method, target, headers, and JSON from a fixture request.
#[derive(Clone, Debug)]
pub(crate) struct CapturedRequest {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: Value,
}

/// A fixture reply with optional headers and configurable body framing.
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Body,
}

impl Reply {
    /// Serializes an OpenAPI-shaped JSON reply.
    pub(crate) fn json(status: u16, body: Value) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Body::Fixed(serde_json::to_vec(&body).unwrap()),
        }
    }
}

/// Framing and delivery of a response body.
pub(crate) enum Body {
    /// Complete content with a known length.
    Fixed(Vec<u8>),
    /// Content sent in HTTP chunks without a declared length.
    Chunked(Vec<Vec<u8>>),
    /// Content stops before the declared length.
    Incomplete {
        declared_length: usize,
        prefix: Vec<u8>,
        /// If present, signals that the server flushed the prefix and holds the connection open.
        stalled: Option<Arc<Notify>>,
    },
}

pub(super) async fn read(
    stream: &mut (impl AsyncRead + Unpin),
) -> io::Result<Option<CapturedRequest>> {
    let mut bytes = Vec::new();
    let header_end = loop {
        let mut chunk = [0; 4096];
        let count = stream.read(&mut chunk).await?;
        if count == 0 {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk[..count]);
        if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            break end + 4;
        }
    };
    let head = std::str::from_utf8(&bytes[..header_end]).unwrap();
    let mut lines = head.split("\r\n");
    let mut start = lines.next().unwrap().split(' ');
    let method = start.next().unwrap().to_owned();
    let path = start.next().unwrap().to_owned();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.to_ascii_lowercase(), value.trim().to_owned()))
        .collect::<BTreeMap<_, _>>();
    let length = headers
        .get("content-length")
        .map_or(0, |value| value.parse::<usize>().unwrap());
    let mut body = bytes.split_off(header_end);
    let received = body.len();
    if length > received {
        body.resize(length, 0);
        stream.read_exact(&mut body[received..]).await?;
    }
    let body = if length == 0 {
        Value::Null
    } else {
        serde_json::from_slice(&body[..length]).unwrap()
    };
    Ok(Some(CapturedRequest {
        method,
        path,
        headers,
        body,
    }))
}

pub(super) async fn write(stream: &mut (impl AsyncWrite + Unpin), reply: Reply) -> io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} Fixture\r\nContent-Type: application/json\r\nConnection: close\r\n",
        reply.status
    );
    match &reply.body {
        Body::Fixed(bytes) => write!(head, "Content-Length: {}\r\n", bytes.len()).unwrap(),
        Body::Chunked(_) => head.push_str("Transfer-Encoding: chunked\r\n"),
        Body::Incomplete {
            declared_length, ..
        } => {
            write!(head, "Content-Length: {declared_length}\r\n").unwrap();
        }
    }
    for (key, value) in reply.headers {
        write!(head, "{key}: {value}\r\n").unwrap();
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    match reply.body {
        Body::Fixed(body) => stream.write_all(&body).await?,
        Body::Chunked(chunks) => {
            for chunk in chunks {
                stream
                    .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
                    .await?;
                stream.write_all(&chunk).await?;
                stream.write_all(b"\r\n").await?;
            }
            stream.write_all(b"0\r\n\r\n").await?;
        }
        Body::Incomplete {
            prefix, stalled, ..
        } => {
            stream.write_all(&prefix).await?;
            stream.flush().await?;
            if let Some(stalled) = stalled {
                stalled.notify_one();
                future::pending::<()>().await;
            }
        }
    }
    stream.shutdown().await
}
