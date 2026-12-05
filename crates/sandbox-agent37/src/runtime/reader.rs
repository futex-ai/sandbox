//! Checked offset and base64 framing shared by process polls and staged downloads.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;

use crate::{
    error::{Error, Result},
    reply,
    transport::exec::HelperOutput,
};

pub(super) const SOURCE: &str = concat!(
    include_str!("helpers/spool.py"),
    include_str!("helpers/reader.py")
);

#[derive(Deserialize, Clone, Copy, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PollStatus {
    Running,
    Ended,
    Failed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    offset: u64,
    data: String,
    status: PollStatus,
}

pub(super) fn decode(
    output: HelperOutput,
    offset: u64,
    maximum: usize,
) -> Result<(Vec<u8>, PollStatus)> {
    if output.exit_code != 0 || !output.no_diagnostics() {
        return Err(Error::InvalidExecReply);
    }
    let Some(reply) = reply::decode::<Reply>(output.stdout.as_bytes()) else {
        return Err(Error::InvalidExecReply);
    };
    if reply.offset != offset || reply.data.len() > maximum.div_ceil(3) * 4 {
        return Err(Error::InvalidExecReply);
    }
    match STANDARD.decode(reply.data) {
        Ok(data) if data.len() <= maximum => Ok((data, reply.status)),
        _ => Err(Error::InvalidExecReply),
    }
}
