//! Typed failures with credential-free diagnostics.

use sandbox_interface::{SandboxStartRefusal, SandboxState, SnapshotCaptureRefusal};
use thiserror::Error;

/// Configuration and provider boundary failures.
#[derive(Debug, Error)]
pub enum Error {
    /// The configured backend ID is unusable.
    #[error("[sandbox_agent37/config] invalid backend ID")]
    InvalidBackendId,
    /// The configured control or exec origin is unusable.
    #[error("[sandbox_agent37/config] expected an exact HTTPS origin")]
    InvalidOrigin,
    /// The configured key cannot be used as an HTTP credential.
    #[error("[sandbox_agent37/config] invalid API key")]
    InvalidApiKey,
    /// The logical profile names or count are invalid.
    #[error("[sandbox_agent37/config] invalid logical profiles")]
    InvalidProfiles,
    /// The create request timeout is outside its supported range.
    #[error("[sandbox_agent37/config] create timeout must be between 1 and 1800 seconds")]
    InvalidCreateTimeout,
    /// The workspace template or its revision pin is invalid.
    #[error("[sandbox_agent37/profile] invalid workspace template")]
    InvalidTemplate,
    /// This instance type is unavailable in the selected region.
    #[error("[sandbox_agent37/profile] instance type is unavailable in the region")]
    UnsupportedRegion,
    /// The shape or disk is unavailable for the instance type.
    #[error("[sandbox_agent37/profile] shape or disk is unavailable for the instance type")]
    UnsupportedProfileSize,
    /// The disk mount path is invalid.
    #[error("[sandbox_agent37/profile] invalid disk mount path")]
    InvalidMountPath,
    /// A deployment convention did not meet its requirements.
    #[error("[sandbox_agent37/config] invalid runtime convention '{field}'")]
    InvalidConvention {
        /// Code-owned setting name.
        field: &'static str,
    },
    /// A private deployment trust root is unreadable.
    #[error("[sandbox_agent37/transport] invalid HTTPS trust root")]
    InvalidTrustRoot,
    /// A verified HTTPS client could not be built.
    #[error("[sandbox_agent37/transport] could not construct HTTPS client")]
    ClientConstruction,
    /// The provider ID cannot be used in an authenticated route.
    #[error("[sandbox_agent37/transport] invalid instance ID")]
    InvalidInstanceId,
    /// Preparing a request failed before dispatch.
    #[error("[sandbox_agent37/transport] could not prepare provider request")]
    InvalidRequest,
    /// The provider response could not confirm an outcome.
    #[error("[sandbox_agent37/transport] provider is unavailable")]
    Unavailable,
    /// The provider did not recognize a resource.
    #[error("[sandbox_agent37/transport] provider resource was not found")]
    NotFound,
    /// The provider rejected authorization on a read or delete.
    #[error("[sandbox_agent37/transport] provider authorization failed")]
    Unauthorized,
    /// The operation used its absolute time budget.
    #[error("[sandbox_agent37/runtime] operation deadline expired")]
    DeadlineExpired,
    /// The sandbox reached its one-shot lifetime limit.
    #[error("[sandbox_agent37/runtime] one-shot lifetime expired")]
    OneShotExpired,
    /// The command may have started and its result could not be recovered by name.
    #[error("[sandbox_agent37/exec] uncertain command delivery")]
    ExecAmbiguous,
    /// The exec envelope or trusted reply failed validation.
    #[error("[sandbox_agent37/exec] invalid helper reply")]
    InvalidExecReply,
    /// Exec cut one of the helper's output streams.
    #[error("[sandbox_agent37/exec] incomplete helper output")]
    TruncatedExecReply,
    /// A lifecycle fence prevented exec.
    #[error("[sandbox_agent37/runtime] sandbox state {state:?} prevents exec")]
    RuntimeStateConflict {
        /// Current sandbox state.
        state: SandboxState,
    },
    /// The template default user is not the configured controller.
    #[error("[sandbox_agent37/runtime] default account check failed")]
    RuntimeDefaultAccount,
    /// A non-root runtime account has an unsafe identity or sudo access.
    #[error("[sandbox_agent37/runtime] restricted account check failed")]
    RuntimeAccountPrivileges,
    /// A foreign listener is reachable by the workload.
    #[error("[sandbox_agent37/runtime] reachable foreign listener")]
    RuntimeListener,
    /// The requested ingress port has a foreign TCP listener.
    #[error("[sandbox_agent37/runtime] foreign ingress listener")]
    ForeignPortListener,
    /// A runtime safety or prerequisite check failed.
    #[error("[sandbox_agent37/runtime] runtime self-check failed")]
    RuntimeSelfCheck,
    /// The provider confirms that no sandbox started.
    #[error("[sandbox_agent37/control] provider refused sandbox start: {refusal}")]
    StartRefused {
        /// Exact reason and any provider-supplied retry timing.
        refusal: SandboxStartRefusal,
    },
    /// The provider confirms that no snapshot was created.
    #[error("[sandbox_agent37/control] provider refused snapshot capture: {refusal}")]
    CaptureRefused {
        /// Exact reason for the refusal.
        refusal: SnapshotCaptureRefusal,
    },
    /// The snapshot reference is outside the configured namespace or lacks its pin.
    #[error("[sandbox_agent37/snapshots] invalid snapshot reference")]
    InvalidSnapshotRef,
    /// Recovery could not prove one resource with the recorded identity.
    #[error("[sandbox_agent37/lifecycle] sandbox create identity conflicts")]
    RecoveryConflict,
}

pub(crate) type Result<T> = std::result::Result<T, Error>;
