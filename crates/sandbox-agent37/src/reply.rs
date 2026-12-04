//! JSON object decoding for provider and helper replies.

use serde::de::DeserializeOwned;

/// Decodes the original bytes so typed decoders can detect repeated keys.
pub(crate) fn decode<T: DeserializeOwned>(body: &[u8]) -> Option<T> {
    decode_with(body, serde_json::from_slice)
}

/// Requires an object before passing the original bytes to a specialized decoder.
pub(crate) fn decode_with<'a, T, E>(
    body: &'a [u8],
    decode: impl FnOnce(&'a [u8]) -> Result<T, E>,
) -> Option<T> {
    let first = body
        .iter()
        .copied()
        .find(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if first != Some(b'{') {
        return None;
    }
    decode(body).ok()
}
