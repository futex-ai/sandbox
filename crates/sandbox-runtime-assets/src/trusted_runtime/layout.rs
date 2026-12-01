//! Validated paths and names for one trusted runtime installation.

use serde::Serialize;
use thiserror::Error;

use super::terminal_record::MAX_SCHEMA_BYTES;

/// Default and only workload account the bootstrap can create.
pub const DEFAULT_WORKLOAD_USER: &str = "sandbox-workload";

/// Drive paths used during trusted cleanup.
#[derive(Clone, Copy, Serialize)]
pub struct DrivePaths {
    /// Mount to unmount before removing drive state.
    #[serde(rename = "drive_mount")]
    pub mount: &'static str,
    /// Temporary directory that holds drive state.
    #[serde(rename = "drive_directory")]
    pub directory: &'static str,
}

/// Shared drive paths for image scrub and restored terminal cleanup.
pub const DRIVE_PATHS: DrivePaths = DrivePaths {
    mount: "/drives/me",
    directory: "/tmp/sandbox-drive",
};

/// Adapter-supplied values for the trusted helpers.
#[derive(Clone, Copy)]
pub struct LayoutParameters<'a> {
    /// Login account that controls staging.
    pub controller: &'a str,
    /// Controller home directory that bootstrap makes private.
    pub controller_home: &'a str,
    /// Private upload directory below the controller home.
    pub staging_root: &'a str,
    /// Private root-owned directory for attempt state and fences.
    pub state_root: &'a str,
    /// Default working directory for workload processes and terminals.
    pub workspace: &'a str,
    /// Schema ID written into durable terminal identities.
    pub terminal_schema: &'a str,
    /// Linux process name used to find terminal supervisors.
    pub terminal_process_name: &'a str,
    /// Prefix of the temporary sibling directory used for atomic file writes.
    pub write_temp_prefix: &'a str,
}

/// A trusted runtime layout checked before it can build a helper request.
#[derive(Clone, Copy)]
pub struct RuntimeLayout<'a>(LayoutParameters<'a>);

/// Invalid trusted runtime configuration.
#[derive(Debug, Error)]
pub enum LayoutError {
    /// A directory is outside the supported absolute path syntax.
    #[error("[sandbox-runtime-assets/layout] {field} must be a canonical absolute directory")]
    InvalidPath {
        /// Name of the layout field.
        field: &'static str,
    },
    /// The staging root is outside its controller's home.
    #[error("[sandbox-runtime-assets/layout] staging root must be below controller home")]
    StagingOutsideHome,
    /// The controller is missing or is the root login.
    #[error("[sandbox-runtime-assets/layout] invalid controller account name")]
    InvalidController,
    /// The terminal schema does not fit the terminal record format.
    #[error("[sandbox-runtime-assets/layout] invalid terminal record schema")]
    InvalidTerminalSchema,
    /// The terminal process name does not fit the Linux supervisor check.
    #[error("[sandbox-runtime-assets/layout] invalid terminal process name")]
    InvalidTerminalProcessName,
    /// The temporary write prefix cannot form one directory name.
    #[error("[sandbox-runtime-assets/layout] invalid atomic-write temporary prefix")]
    InvalidWriteTempPrefix,
}

impl<'a> RuntimeLayout<'a> {
    /// Checks layout syntax and the limits of the helper wire formats.
    pub const fn new(parameters: LayoutParameters<'a>) -> Result<Self, LayoutError> {
        let directories = [
            ("controller home", parameters.controller_home),
            ("staging root", parameters.staging_root),
            ("root state", parameters.state_root),
            ("workspace", parameters.workspace),
        ];
        let mut index = 0;
        while index < directories.len() {
            let (field, path) = directories[index];
            if !valid_absolute_path(path) {
                return Err(LayoutError::InvalidPath { field });
            }
            index += 1;
        }
        if !inside(parameters.staging_root, parameters.controller_home) {
            return Err(LayoutError::StagingOutsideHome);
        }
        if !valid_identifier(parameters.controller, usize::MAX)
            || matches!(parameters.controller.as_bytes(), b"root")
        {
            return Err(LayoutError::InvalidController);
        }
        if !valid_identifier(parameters.terminal_schema, MAX_SCHEMA_BYTES) {
            return Err(LayoutError::InvalidTerminalSchema);
        }
        if !valid_identifier(parameters.terminal_process_name, 15) {
            return Err(LayoutError::InvalidTerminalProcessName);
        }
        if !valid_write_prefix(parameters.write_temp_prefix) {
            return Err(LayoutError::InvalidWriteTempPrefix);
        }
        Ok(Self(parameters))
    }

    /// Returns the checked values for command, bundle, and path construction.
    pub const fn parameters(&self) -> LayoutParameters<'a> {
        self.0
    }

    /// Returns the terminal directory below the checked root state.
    pub fn terminal_storage_path(&self) -> String {
        format!("{}/terminals", self.0.state_root)
    }
}

const fn valid_absolute_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'/' {
        return false;
    }
    let mut start = 1;
    let mut end = 1;
    while end <= bytes.len() {
        if end == bytes.len() || bytes[end] == b'/' {
            let length = end - start;
            if length == 0
                || (length == 1 && bytes[start] == b'.')
                || (length == 2 && bytes[start] == b'.' && bytes[start + 1] == b'.')
            {
                return false;
            }
            start = end + 1;
        } else if bytes[end] == 0 {
            return false;
        }
        end += 1;
    }
    true
}

const fn inside(path: &str, home: &str) -> bool {
    let path = path.as_bytes();
    let home = home.as_bytes();
    if path.len() <= home.len() || path[home.len()] != b'/' {
        return false;
    }
    let mut index = 0;
    while index < home.len() {
        if path[index] != home[index] {
            return false;
        }
        index += 1;
    }
    true
}

const fn valid_identifier(value: &str, limit: usize) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > limit || matches!(bytes, b"." | b"..") {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if !byte.is_ascii_alphanumeric() && !matches!(byte, b'.' | b'_' | b'-') {
            return false;
        }
        index += 1;
    }
    true
}

const fn valid_write_prefix(prefix: &str) -> bool {
    let bytes = prefix.as_bytes();
    if bytes.is_empty() || bytes.len() > 255 - 32 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes[index], 0 | b'/') {
            return false;
        }
        index += 1;
    }
    true
}

#[cfg(test)]
#[path = "_tests_/layout_tests.rs"]
mod layout_tests;
