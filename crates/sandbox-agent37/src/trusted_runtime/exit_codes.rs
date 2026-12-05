//! Exact exit codes reported by the trusted Python helpers.

/// The requested file or terminal record was absent.
pub const NOT_FOUND: i32 = 44;
/// The file root path failed validation.
pub const INVALID_ROOT: i32 = 45;
/// A helper found an unsafe path or a nonregular file.
pub const NOT_REGULAR: i32 = 46;
/// A file or payload exceeded the transfer bound.
pub const TOO_LARGE: i32 = 47;
/// The file path below the root failed validation.
pub const INVALID_PATH: i32 = 48;
/// A helper refused the operation or encountered an internal failure.
pub const FAILED: i32 = 49;
/// A trusted fence had already revoked the atomic write.
pub const WRITE_REVOKED: i32 = 50;
/// Terminal bytes may have reached the PTY before the operation failed.
pub const TERMINAL_DELIVERY_UNKNOWN: i32 = 50;
/// Staged bytes did not match the helper request.
pub const STAGED_PAYLOAD_INVALID: i32 = 51;
/// File reconciliation confirmed the exact replacement.
pub const WRITE_COMMITTED: i32 = 51;
/// File reconciliation could not confirm a commit or revocation.
pub const RECONCILIATION_FAILED: i32 = 52;
/// The terminal input budget expired before dispatch.
pub const TERMINAL_INPUT_EXPIRED: i32 = 53;

/// The terminal supervisor acknowledged complete input delivery.
pub const TERMINAL_INPUT_ACK: &str = "{}\n";
