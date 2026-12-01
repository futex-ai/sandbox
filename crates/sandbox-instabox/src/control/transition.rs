//! Suspend and resume mutations with exact operation acknowledgment.

use sandbox_interface::{SandboxStartRefusal, TemporaryStartRefusalReason};
use tokio::time::{Instant, timeout_at};
use uuid::Uuid;

use crate::{
    error::{Error, Result},
    transport::{
        identifiers::valid_machine_id,
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
    },
};

use super::{
    acknowledgment,
    client::ReqwestInstaboxControlApi,
    operation::{Operation, OperationKind, OperationState},
    payload::{self, InstaboxProviderError},
    polling, refusal,
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Transition {
    Suspend,
    Resume,
}

impl Transition {
    fn request(self, id: &str) -> InstaboxHttpRequest {
        let (route, body) = match self {
            Self::Suspend => (
                InstaboxRoute::SuspendMachine(id.to_owned()),
                b"{}".as_slice(),
            ),
            Self::Resume => (
                InstaboxRoute::ResumeMachine(id.to_owned()),
                br#"{"vault":false}"#.as_slice(),
            ),
        };
        InstaboxHttpRequest {
            method: InstaboxHttpMethod::Post,
            route,
            body: Some(body.to_vec()),
            idempotency_key: Some(Uuid::new_v4().to_string()),
        }
    }

    fn operation_kind(self) -> OperationKind {
        match self {
            Self::Suspend => OperationKind::Suspend,
            Self::Resume => OperationKind::Resume,
        }
    }
}

pub(super) async fn apply(
    client: &ReqwestInstaboxControlApi,
    id: &str,
    deadline: Instant,
    transition: Transition,
) -> Result<()> {
    if !valid_machine_id(id) {
        return Err(Error::InvalidRequest);
    }
    match timeout_at(deadline, dispatch(client, id, deadline, transition)).await {
        Ok(result) => result,
        Err(_) => Err(Error::Unavailable),
    }
}

async fn dispatch(
    client: &ReqwestInstaboxControlApi,
    id: &str,
    deadline: Instant,
    transition: Transition,
) -> Result<()> {
    let mut can_wait_for_conflict = true;
    while Instant::now() < deadline {
        let reply = client.transport.send(transition.request(id)).await?;
        if reply.status == 202 {
            let operation: Operation = payload::decode(&reply.body)?;
            if operation.kind != transition.operation_kind() {
                return Err(Error::InvalidResponse);
            }
            let terminal = polling::wait_for_terminal(client, operation, id, deadline).await?;
            return completed(transition, terminal);
        }
        if let Some(error) = InstaboxProviderError::from_envelope(&reply.body) {
            if reply.status == 409
                && can_wait_for_conflict
                && polling::wait_for_conflict(client, id, &error, deadline).await?
            {
                can_wait_for_conflict = false;
                continue;
            }
            if transition == Transition::Resume
                && let Some(refusal) =
                    resume_refusal(reply.status, &error, reply.retry_after.as_deref())
            {
                return Err(Error::StartRefused { refusal });
            }
        }
        return Err(acknowledgment::mutation_status(reply.status));
    }
    Err(Error::Unavailable)
}

fn completed(transition: Transition, operation: Operation) -> Result<()> {
    if operation.state == OperationState::Succeeded {
        return Ok(());
    }
    if transition == Transition::Resume
        && operation
            .error
            .is_some_and(|error| error.code == "restore_failed")
    {
        return Err(Error::RestoreFailed);
    }
    Err(Error::Unavailable)
}

fn resume_refusal(
    status: u16,
    error: &InstaboxProviderError,
    header: Option<&str>,
) -> Option<SandboxStartRefusal> {
    if status == 409 && error.code == "machine_cooldown" {
        return Some(SandboxStartRefusal::Temporary {
            reason: TemporaryStartRefusalReason::RateLimited,
            retry: refusal::retry_timing(error, header),
        });
    }
    refusal::start_refusal(status, error, header)
}
