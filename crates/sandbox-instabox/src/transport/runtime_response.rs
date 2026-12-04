//! Bounded runtime response bodies and pre-start refusal evidence.

use std::time::Duration;

use futures_util::stream;
use reqwest::Response;
use tokio::time::timeout;

use crate::{
    control::{acknowledgment::confirmed_mutation_rejection, payload::InstaboxProviderError},
    error::{Error, Result},
};

use super::runtime::InstaboxByteStream;

const ERROR_REPLY_BYTES: usize = 64 * 1024;
const BODY_STALL: Duration = Duration::from_secs(35);

pub(super) async fn exec_error(response: Response) -> Error {
    if response.status().as_u16() == 402 {
        return Error::DeliveryAmbiguous;
    }
    match confirmed_rejection(response).await {
        Some(cause) => Error::ExecRefused(Box::new(cause)),
        None => Error::DeliveryAmbiguous,
    }
}

pub(super) fn byte_stream(response: Response) -> InstaboxByteStream {
    let bytes = stream::unfold(Some(response), |response| async move {
        let mut response = response?;
        match timeout(BODY_STALL, response.chunk()).await {
            Ok(Ok(Some(chunk))) => Some((Ok(chunk.to_vec()), Some(response))),
            Ok(Ok(None)) => None,
            _ => Some((Err(Error::DeliveryAmbiguous), None)),
        }
    });
    InstaboxByteStream::new(Box::pin(bytes))
}

pub(super) async fn file_error(response: Response) -> Error {
    match response.status().as_u16() {
        400 => Error::InvalidRequest,
        401 | 403 => Error::Unauthorized,
        404 => Error::NotFound,
        409 | 429 => match confirmed_rejection(response).await {
            Some(_) => Error::Unavailable,
            None => Error::DeliveryAmbiguous,
        },
        _ => Error::DeliveryAmbiguous,
    }
}

async fn confirmed_rejection(response: Response) -> Option<Error> {
    let status = response.status().as_u16();
    if !matches!(status, 400..=404 | 409 | 429) {
        return None;
    }
    let body = bounded_body(response, ERROR_REPLY_BYTES).await.ok()?;
    let error = InstaboxProviderError::from_envelope(&body)?;
    confirmed_mutation_rejection(status, &error)
}

pub(super) async fn bounded_body(mut response: Response, limit: usize) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(Error::DeliveryAmbiguous);
    }
    let mut body = Vec::new();
    loop {
        match timeout(BODY_STALL, response.chunk()).await {
            Ok(Ok(Some(chunk))) if chunk.len() <= limit.saturating_sub(body.len()) => {
                body.extend_from_slice(&chunk);
            }
            Ok(Ok(None)) => return Ok(body),
            _ => return Err(Error::DeliveryAmbiguous),
        }
    }
}
