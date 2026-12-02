//! Sleep and start acknowledgments and retry classification.

use reqwest::StatusCode;

use crate::{
    error::{Error, Result},
    transport::{HttpsClient, InstanceId, Route},
};

use super::refusal::{self, Code};

/// Provider mutation that changes an instance's power state.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum PowerAction {
    /// Checkpoint and sleep a running instance.
    Sleep,
    /// Wake a sleeping instance or start a stopped one.
    Start,
}

/// Outcome of one sleep or start request.
#[derive(Eq, PartialEq)]
pub(crate) enum PowerOutcome {
    /// Agent37 accepted the mutation. Confirm it with an immediate read.
    Accepted,
    /// Recheck the instance after a wait to see if it still needs the mutation.
    CheckBeforeRetry,
}

/// Sends one power mutation and classifies its response.
pub(super) async fn change(
    client: &HttpsClient,
    id: &InstanceId,
    action: PowerAction,
) -> Result<PowerOutcome> {
    let route = match action {
        PowerAction::Sleep => Route::Sleep(id),
        PowerAction::Start => Route::Start(id),
    };
    let response = match client.send(route, None).await {
        Ok(response) => response,
        Err(Error::Unavailable) => return Ok(PowerOutcome::CheckBeforeRetry),
        Err(error) => return Err(error),
    };
    let code = refusal::control_code(&response);
    match (action, response.status, code) {
        (_, StatusCode::OK, _)
        | (PowerAction::Start, StatusCode::ACCEPTED, _)
        | (PowerAction::Sleep, StatusCode::BAD_GATEWAY, Some(Code::MemoryNotSaved)) => {
            Ok(PowerOutcome::Accepted)
        }
        (_, StatusCode::BAD_REQUEST, _) | (_, StatusCode::CONFLICT, Some(Code::TryAgain)) => {
            Ok(PowerOutcome::CheckBeforeRetry)
        }
        (_, StatusCode::NOT_FOUND, _) => Err(Error::NotFound),
        (PowerAction::Sleep, _, _) => Err(Error::Unavailable),
        (PowerAction::Start, _, _) => Err(refusal::start_failure(
            &response,
            code,
            (StatusCode::CONFLICT, Code::CapacityUnavailable),
        )),
    }
}
