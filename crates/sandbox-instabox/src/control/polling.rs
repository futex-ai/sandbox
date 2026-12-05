//! Scoped progress polling for machine mutations and conflicts.

use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::identifiers::valid_operation_id,
};

use super::{
    api::InstaboxControlApi,
    client::ReqwestInstaboxControlApi,
    operation::{Operation, OperationState},
    payload::InstaboxProviderError,
};

const POLL_WAIT_SECONDS: u8 = 30;

/// Waits for the reported operation to finish before another mutation.
pub(super) async fn wait_for_conflict(
    client: &ReqwestInstaboxControlApi,
    machine_id: &str,
    error: &InstaboxProviderError,
    deadline: Instant,
) -> Result<bool> {
    let Some(id) = &error.operation_id else {
        return Ok(false);
    };
    if error.code != "operation_conflict" {
        return Ok(false);
    }
    let operation = read_operation(client, id, deadline).await?;
    wait_for_terminal(client, operation, machine_id, deadline).await?;
    Ok(true)
}

/// Accepts completion only for the original operation and machine.
pub(super) async fn wait_for_terminal(
    client: &ReqwestInstaboxControlApi,
    mut operation: Operation,
    machine_id: &str,
    deadline: Instant,
) -> Result<Operation> {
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
            OperationState::Succeeded | OperationState::Failed => return Ok(operation),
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
