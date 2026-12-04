//! Verified terminal payload delivery with an exact normal acknowledgment.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{
    BackendInputRequest, Error, ResourceKind, Result, TERMINAL_INPUT_MAX_BYTES, TerminalState,
};
use sandbox_runtime_assets::trusted_runtime::{
    exit_codes, manifest::Manifest, staged::StagedPayload,
};
use tokio::{sync::oneshot, time::Instant};

use crate::{
    InstaboxSandboxBackend, error,
    transport::runtime::MAX_STDIN_BYTES,
    trusted_runtime::{attempt::Attempt, budget::StepError},
};

use super::{
    attempt::{COMMAND_BUDGET, TerminalAccess, bounded, refused},
    identity, record,
};

const MAX_INLINE_BYTES: usize = MAX_STDIN_BYTES / 4 * 3;

/// Sends one input to the selected terminal.
pub(crate) async fn write(
    backend: &InstaboxSandboxBackend,
    request: BackendInputRequest,
    prefix: &str,
) -> Result<()> {
    if request.input.len() > TERMINAL_INPUT_MAX_BYTES {
        return Err(Error::InputTooLarge {
            limit: TERMINAL_INPUT_MAX_BYTES,
        });
    }
    let identity = identity::parse(&request.terminal_provider_ref)?;
    let completion = Instant::now() + COMMAND_BUDGET;
    let access =
        TerminalAccess::open(backend, &request.sandbox_provider_ref, prefix, completion).await?;
    let record = record::resolve(&access, &identity, completion, None).await?;
    if record.state != TerminalState::Ready {
        return Err(Error::TerminalStateConflict {
            state: record.state,
        });
    }

    let cutoff = access.cutoff(completion)?;
    let attempt = access
        .prepare(
            Manifest::TerminalInput {
                terminal_id: record.identity.terminal_id,
                expected: record.identity.selector,
                tag_prefix: prefix.to_owned(),
                payload: StagedPayload::new(&request.input),
            },
            cutoff,
        )
        .await?;
    let mut staging = attempt.abandon_on_drop();
    let (finished, outcome) = oneshot::channel();
    let unavailable = access.unavailable();
    // A pending native upload must finish or reach its cutoff before staging is removed.
    let _worker = tokio::spawn(async move {
        let result = deliver(&attempt, request.input, &finished, cutoff, unavailable).await;
        staging.clean(completion).await;
        let _ = finished.send(result);
    });
    match outcome.await {
        Ok(result) => result,
        Err(_) => Err(Error::DeliveryUnknown),
    }
}

async fn deliver(
    attempt: &Attempt,
    bytes: Vec<u8>,
    finished: &oneshot::Sender<Result<()>>,
    cutoff: Instant,
    unavailable: Error,
) -> Result<()> {
    if finished.is_closed() {
        return Err(unavailable);
    }
    let stdin = if bytes.len() <= MAX_INLINE_BYTES {
        Some(STANDARD.encode(bytes))
    } else {
        if bounded(cutoff, attempt.upload_terminal_input(bytes))
            .await
            .is_err()
        {
            return Err(unavailable);
        }
        None
    };
    let Ok(request) = attempt.prepare_terminal_input(stdin) else {
        return Err(unavailable);
    };
    if finished.is_closed() {
        return Err(unavailable);
    }
    let output = match bounded(cutoff, attempt.run_prepared(request)).await {
        Ok(output) => output,
        Err(StepError::Failed(error::Error::ExecRefused(cause))) => {
            return Err(refused(*cause, unavailable));
        }
        Err(_) => return Err(Error::DeliveryUnknown),
    };
    match (output.exit_code, output.normal_stdout()) {
        (0, Some(exit_codes::TERMINAL_INPUT_ACK)) => Ok(()),
        (exit_codes::NOT_FOUND, Some("")) => Err(Error::NotFound {
            resource: ResourceKind::Terminal,
        }),
        (exit_codes::NOT_REGULAR | exit_codes::FAILED, Some("")) => Err(Error::internal_message(
            "InstaBox terminal input was refused",
        )),
        (exit_codes::STAGED_PAYLOAD_INVALID | exit_codes::TERMINAL_INPUT_EXPIRED, Some("")) => {
            Err(unavailable)
        }
        _ => Err(Error::DeliveryUnknown),
    }
}
