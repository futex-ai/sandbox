//! Isolated file contents and provider reply faults for the TLS fake.

use std::collections::{BTreeMap, BTreeSet};

use super::wire::ReplyHold;

#[derive(Clone, Copy)]
pub(crate) enum UploadFault {
    Path,
    Size,
    Digest,
    Created,
    Refused,
}

#[derive(Clone, Copy)]
pub(crate) enum DownloadFault {
    Path,
    ContentLength,
    ShortBody,
    MissingContentLength,
    PartialStatus,
    SameSizeTamper,
}

#[derive(Clone, Copy)]
pub(crate) enum ExportFault {
    Attempt,
    ChunkSize,
}

#[derive(Default)]
pub(crate) struct FileState {
    pub(crate) contents: BTreeMap<(String, String, String), Vec<u8>>,
    pub(crate) fences: BTreeSet<String>,
    pub(crate) upload_fault: Option<UploadFault>,
    pub(crate) upload_hold: Option<ReplyHold>,
    pub(crate) download_fault: Option<DownloadFault>,
    pub(crate) download_hold: Option<ReplyHold>,
    pub(crate) export_fault: Option<ExportFault>,
    pub(crate) read_exit: Option<i32>,
    pub(crate) assemble_exit: Option<i32>,
    pub(crate) write_exit: Option<i32>,
    pub(crate) write_refusal: Option<(u16, &'static str)>,
    pub(crate) write_hold: Option<ReplyHold>,
    pub(crate) cleanup_refusal: Option<(u16, &'static str)>,
    pub(crate) write_committed: bool,
    pub(crate) cleanup_failure: bool,
}
