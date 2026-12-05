//! Recent machine operations used to identify automatic suspension and resume.

use serde::Deserialize;

use super::operation::OperationState;

/// Bounded log metadata. The decoder leaves console output unread.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineLogs {
    /// Provider machine ID.
    pub machine_id: String,
    /// Recent operations in oldest-first order.
    pub operations: Option<Vec<LoggedOperation>>,
}

/// The operation facts that prove a wake-on-use transition.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoggedOperation {
    /// Provider machine ID named by this operation.
    pub machine_id: String,
    /// The kind of change made by the provider.
    #[serde(rename = "type")]
    pub kind: LoggedOperationKind,
    /// State when the provider returned the log.
    pub state: OperationState,
    /// The provider's reason for starting this operation.
    pub trigger: Option<OperationTrigger>,
}

/// Machine operations relevant to wake-on-use.
#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LoggedOperationKind {
    /// Saved machine state and suspended it.
    Suspend,
    /// Resumed a suspended machine.
    Resume,
    /// Any other provider operation.
    #[serde(other)]
    Other,
}

/// Provider triggers relevant to wake-on-use.
#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OperationTrigger {
    /// The configured idle timeout expired.
    Idle,
    /// The host needed to reduce memory use.
    MemoryPressure,
    /// Machine use triggered the operation.
    Request,
    /// Any other provider trigger.
    #[serde(other)]
    Other,
}
