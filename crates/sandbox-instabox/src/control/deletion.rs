//! Exact machine deletion and bounded operation polling.

use std::time::Duration;

use chrono::Utc;
use tokio::time::{Instant, sleep, timeout_at};
use uuid::Uuid;

use crate::{
    error::{Error, Result},
    transport::{
        identifiers::{valid_machine_id, valid_operation_id},
        request::{InstaboxHttpMethod, InstaboxHttpRequest, InstaboxRoute},
    },
};

use super::{
    acknowledgment,
    api::InstaboxControlApi,
    client::ReqwestInstaboxControlApi,
    operation::{Operation, OperationKind, OperationState},
    payload::{self, InstaboxProviderError},
    refusal,
};

const DESTROY_BUDGET: Duration = Duration::from_secs(120);
const POLL_WAIT_SECONDS: u8 = 30;

pub(super) async fn delete(client: &ReqwestInstaboxControlApi, id: &str) -> Result<()> {
    if !valid_machine_id(id) {
        return Err(Error::InvalidRequest);
    }
    let deadline = Instant::now()
        .checked_add(DESTROY_BUDGET)
        .ok_or(Error::Unavailable)?;
    match timeout_at(deadline, delete_until_complete(client, id, deadline)).await {
        Ok(result) => result,
        Err(_) => Err(Error::Unavailable),
    }
}

async fn delete_until_complete(
    client: &ReqwestInstaboxControlApi,
    id: &str,
    deadline: Instant,
) -> Result<()> {
    while Instant::now() < deadline {
        let response = client
            .transport
            .send(InstaboxHttpRequest {
                method: InstaboxHttpMethod::Delete,
                route: InstaboxRoute::Machine(id.to_owned()),
                body: None,
                idempotency_key: Some(Uuid::new_v4().to_string()),
            })
            .await?;
        match response.status {
            404 => return Ok(()),
            202 => {
                let operation: Operation = payload::decode(&response.body)?;
                if operation.kind != OperationKind::Delete {
                    return Err(Error::InvalidResponse);
                }
                return match wait_for_terminal(client, operation, id, deadline).await? {
                    OperationState::Succeeded => Ok(()),
                    _ => Err(Error::Unavailable),
                };
            }
            409 => {
                if let Some(error) = InstaboxProviderError::from_envelope(&response.body)
                    && error.code == "operation_conflict"
                {
                    wait_after_conflict(
                        client,
                        id,
                        deadline,
                        &error,
                        response.retry_after.as_deref(),
                    )
                    .await?;
                } else {
                    return Err(acknowledgment::mutation_status(409));
                }
            }
            status => return Err(acknowledgment::mutation_status(status)),
        }
    }
    Err(Error::Unavailable)
}

async fn wait_after_conflict(
    client: &ReqwestInstaboxControlApi,
    machine_id: &str,
    deadline: Instant,
    error: &InstaboxProviderError,
    header: Option<&str>,
) -> Result<()> {
    if let Some(id) = &error.operation_id {
        let operation = read_operation(client, id, deadline).await?;
        wait_for_terminal(client, operation, machine_id, deadline).await?;
        return Ok(());
    }
    if !error.retryable {
        return Err(acknowledgment::mutation_status(409));
    }
    let retry = refusal::retry_timing(error, header);
    let delay = retry
        .retry_after
        .or_else(|| {
            retry
                .next_start_at
                .map(|at| (at - Utc::now()).to_std().unwrap_or_default())
        })
        .unwrap_or(Duration::from_secs(1));
    sleep(delay.min(deadline.saturating_duration_since(Instant::now()))).await;
    Ok(())
}

async fn wait_for_terminal(
    client: &ReqwestInstaboxControlApi,
    mut operation: Operation,
    machine_id: &str,
    deadline: Instant,
) -> Result<OperationState> {
    let id = operation.id.clone();
    let kind = operation.kind;
    if !valid_operation_id(&id) {
        return Err(Error::InvalidResponse);
    }
    loop {
        if operation.machine_id != machine_id || operation.kind != kind {
            return Err(Error::InvalidResponse);
        }
        match operation.state {
            terminal @ (OperationState::Succeeded | OperationState::Failed) => return Ok(terminal),
            OperationState::Queued | OperationState::Running => {
                operation = read_operation(client, &id, deadline).await?;
            }
        }
    }
}

async fn read_operation(
    client: &ReqwestInstaboxControlApi,
    id: &str,
    deadline: Instant,
) -> Result<Operation> {
    if !valid_operation_id(id) {
        return Err(Error::InvalidResponse);
    }
    if Instant::now() >= deadline {
        return Err(Error::Unavailable);
    }
    match client.get_operation(id, POLL_WAIT_SECONDS).await {
        Err(Error::NotFound) => Err(Error::Unavailable),
        result => result,
    }
}

#[cfg(test)]
#[path = "_tests_/deletion_tests.rs"]
mod deletion_tests;
