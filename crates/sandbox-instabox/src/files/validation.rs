//! Lexical file-path and byte bounds checked before provider access.

use sandbox_interface::{Error, FILE_TRANSFER_MAX_BYTES, FILE_TRANSFER_PATH_MAX_BYTES, Result};

/// Checks lexical file paths and the shared transfer size bound before runtime access.
pub(crate) fn validate(root: &str, path: &str, size: usize) -> Result<()> {
    for (field, value) in [("root", root), ("path", path)] {
        if value.len() > FILE_TRANSFER_PATH_MAX_BYTES {
            return Err(Error::TextTooLarge {
                field,
                limit: FILE_TRANSFER_PATH_MAX_BYTES,
            });
        }
    }
    if root != "/" && !root.strip_prefix('/').is_some_and(valid_parts) {
        return Err(Error::InvalidFilePath { field: "root" });
    }
    if !valid_parts(path) {
        return Err(Error::InvalidFilePath { field: "path" });
    }
    if size > FILE_TRANSFER_MAX_BYTES {
        return Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        });
    }
    Ok(())
}

fn valid_parts(path: &str) -> bool {
    !path.contains('\0') && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}
