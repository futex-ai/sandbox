//! Source map for real-UID manifests loaded by the production loader.

use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};

pub(super) const LOADER: &str = include_str!("../../src/trusted_runtime/helpers/loader.py");

pub(super) fn sources() -> BTreeMap<&'static str, String> {
    macro_rules! helper {
        ($name:literal) => {
            (
                $name,
                include_str!(concat!("../../src/trusted_runtime/helpers/", $name, ".py")),
            )
        };
    }
    [
        helper!("common"),
        helper!("process"),
        helper!("files"),
        ("writer", sandbox_runtime_assets::REGULAR_FILE_WRITE),
        ("cleanup", sandbox_runtime_assets::REGULAR_FILE_CLEANUP),
        helper!("terminal_storage"),
        helper!("terminal_identity"),
        helper!("terminal_pty"),
        helper!("terminal"),
        helper!("terminal_control"),
        helper!("terminal_cleanup"),
    ]
    .into_iter()
    .map(|(name, source)| (name, STANDARD.encode(source)))
    .collect()
}
