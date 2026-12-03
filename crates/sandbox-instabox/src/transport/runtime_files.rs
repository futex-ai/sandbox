//! Verified native transfer of private staging chunks over InstaBox HTTPS.

use std::{fmt, time::Duration};

use percent_encoding::percent_decode;
use reqwest::{Method, header};
use sandbox_runtime_assets::trusted_runtime::staged::{CHUNK_BYTES, digest};
use serde::Deserialize;

use crate::error::{Error, Result};

use super::{
    http::ReqwestInstaboxHttpTransport,
    runtime::{bounded_body, runtime_error},
    runtime_route::StagedFile,
};

const UPLOAD_REPLY_LIMIT: usize = 4096;
const RAW_CONTENT_TYPE: &str = "application/octet-stream";

/// One bounded raw upload to private staging.
pub struct StagedUpload {
    /// The exact staging file to create.
    pub target: StagedFile,
    /// Exact bytes sent as the request body.
    pub bytes: Vec<u8>,
    /// Remaining budget for the HTTPS exchange.
    pub timeout: Duration,
}

impl fmt::Debug for StagedUpload {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StagedUpload")
            .field("byte_count", &self.bytes.len())
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

/// One bounded raw download of a declared private export chunk.
#[derive(Debug)]
pub struct ChunkDownload {
    /// The staging chunk named by the trusted export.
    pub target: StagedFile,
    /// Exact size declared by the trusted export.
    pub expected_bytes: usize,
    /// Remaining budget for the HTTPS exchange.
    pub timeout: Duration,
}

#[derive(Deserialize)]
struct FileWritten {
    path: String,
    size: usize,
    sha256: String,
    created: bool,
}

impl fmt::Debug for FileWritten {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FileWritten")
            .field("size", &self.size)
            .field("created", &self.created)
            .finish_non_exhaustive()
    }
}

impl ReqwestInstaboxHttpTransport {
    pub(super) async fn upload_file(&self, request: StagedUpload) -> Result<()> {
        let size = request.bytes.len();
        if !(1..=request.target.upload_limit()).contains(&size) {
            return Err(Error::InvalidRequest);
        }
        let expected_digest = digest(&request.bytes);
        let (route, path) = request.target.upload_route();
        let response = self
            .runtime_request(Method::PUT, &route, request.timeout)?
            .header(header::CONTENT_TYPE, RAW_CONTENT_TYPE)
            .body(request.bytes)
            .send()
            .await;
        let Ok(response) = response else {
            return Err(Error::DeliveryAmbiguous);
        };
        if !matches!(response.status().as_u16(), 200 | 201) {
            return Err(runtime_error(response, Error::Unavailable).await);
        }
        let bytes = bounded_body(response, UPLOAD_REPLY_LIMIT).await?;
        let Ok(written) = serde_json::from_slice::<FileWritten>(&bytes) else {
            return Err(Error::InvalidResponse);
        };
        if written.path != path
            || written.size != size
            || written.sha256 != expected_digest
            || !written.created
        {
            return Err(Error::InvalidResponse);
        }
        Ok(())
    }

    pub(super) async fn download_chunk(&self, request: ChunkDownload) -> Result<Vec<u8>> {
        let size = request.expected_bytes;
        if !(1..=CHUNK_BYTES).contains(&size) {
            return Err(Error::InvalidRequest);
        }
        let (route, path) = request.target.download_route()?;
        let response = self
            .runtime_request(Method::GET, &route, request.timeout)?
            .header(header::ACCEPT, RAW_CONTENT_TYPE)
            .send()
            .await;
        let Ok(response) = response else {
            return Err(Error::Unavailable);
        };
        if response.status() != 200 {
            return Err(runtime_error(response, Error::Unavailable).await);
        }
        let observed_path = response.headers().get("x-instabox-file-path");
        let observed_size = response
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|size| size.to_str().ok())
            .and_then(|size| size.parse().ok());
        if observed_size != Some(size)
            || !observed_path.is_some_and(|value| percent_decode(value.as_bytes()).eq(path.bytes()))
        {
            return Err(Error::InvalidResponse);
        }
        let bytes = bounded_body(response, size).await?;
        if bytes.len() != size {
            return Err(Error::InvalidResponse);
        }
        Ok(bytes)
    }
}

#[cfg(test)]
#[path = "_tests_/runtime_file_tests.rs"]
mod runtime_file_tests;
