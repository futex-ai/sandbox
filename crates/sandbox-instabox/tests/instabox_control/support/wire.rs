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
    pub(crate) raw_body: Vec<u8>,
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

    pub(super) fn held(mut self, hold: Option<ReplyHold>) -> Self {
        if let Some(hold) = hold {
            let Body::Fixed(bytes) = self.body else {
                panic!("only a fixed reply can be held");
            };
            self.body = Body::Held { bytes, hold };
        }
        self
    }
}

/// Holds a fixed reply after the server has received and handled the request.
#[derive(Clone, Default)]
pub(crate) struct ReplyHold {
    pub(crate) received: Arc<Notify>,
    pub(crate) resume: Arc<Notify>,
}

/// Framing and delivery of a response body.
pub(crate) enum Body {
    /// Complete content with a known length.
    Fixed(Vec<u8>),
    Held {
        bytes: Vec<u8>,
        hold: ReplyHold,
    },
    HeadHeld {
        bytes: Vec<u8>,
        hold: ReplyHold,
    },
    /// Content sent in HTTP chunks without a declared length.
    Chunked(Vec<Vec<u8>>),
    /// Chunked replies with barriers that coordinate separate requests.
    Streaming {
        segments: Vec<Segment>,
        stall: bool,
    },
    /// Content stops before the declared length.
    Incomplete {
        declared_length: usize,
        prefix: Vec<u8>,
        /// If present, signals that the server flushed the prefix and holds the connection open.
        stalled: Option<Arc<Notify>>,
    },
}

/// One HTTP chunk and optional barriers before and after delivery.
pub(crate) struct Segment {
    pub(crate) bytes: Vec<u8>,
    pub(crate) wait: Option<Arc<Notify>>,
    pub(crate) sent: Option<Arc<Notify>>,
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
    body.truncate(length);
    let parsed = if body.is_empty()
        || headers
            .get("content-type")
            .is_none_or(|value| !value.starts_with("application/json"))
    {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap()
    };
    Ok(Some(CapturedRequest {
        method,
        path,
        headers,
        body: parsed,
        raw_body: body,
    }))
}

pub(super) async fn write(stream: &mut (impl AsyncWrite + Unpin), reply: Reply) -> io::Result<()> {
    if let Body::HeadHeld { hold, .. } = &reply.body {
        hold.received.notify_one();
        hold.resume.notified().await;
    }
    let mut head = format!("HTTP/1.1 {} Fixture\r\nConnection: close\r\n", reply.status);
    if !reply
        .headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case("content-type"))
    {
        head.push_str("Content-Type: application/json\r\n");
    }
    match &reply.body {
        Body::Fixed(bytes) | Body::Held { bytes, .. } | Body::HeadHeld { bytes, .. } => {
            write!(head, "Content-Length: {}\r\n", bytes.len()).unwrap();
        }
        Body::Chunked(_) | Body::Streaming { .. } => {
            head.push_str("Transfer-Encoding: chunked\r\n")
        }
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
        Body::Fixed(body) | Body::HeadHeld { bytes: body, .. } => stream.write_all(&body).await?,
        Body::Held { bytes, hold } => {
            stream.flush().await?;
            hold.received.notify_one();
            hold.resume.notified().await;
            stream.write_all(&bytes).await?;
        }
        Body::Chunked(chunks) => {
            for chunk in chunks {
                write_chunk(stream, &chunk).await?;
            }
            stream.write_all(b"0\r\n\r\n").await?;
        }
        Body::Streaming { segments, stall } => {
            stream.flush().await?;
            for segment in segments {
                if let Some(wait) = segment.wait {
                    wait.notified().await;
                }
                write_chunk(stream, &segment.bytes).await?;
                stream.flush().await?;
                if let Some(sent) = segment.sent {
                    sent.notify_one();
                }
            }
            if stall {
                future::pending::<()>().await;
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

async fn write_chunk(stream: &mut (impl AsyncWrite + Unpin), bytes: &[u8]) -> io::Result<()> {
    if !bytes.is_empty() {
        stream
            .write_all(format!("{:x}\r\n", bytes.len()).as_bytes())
            .await?;
        stream.write_all(bytes).await?;
        stream.write_all(b"\r\n").await?;
    }
    Ok(())
}
