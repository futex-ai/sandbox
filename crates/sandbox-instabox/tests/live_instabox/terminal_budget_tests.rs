//! Terminal operation diagnostics and a successful read with zero wait.

use std::{
    future::Future,
    time::{Duration, Instant},
};

use sandbox_interface::{Result, SandboxLifetime, SandboxTerminals, TerminalState};

use super::{
    support::{LiveCase, LiveResult, LiveStage, agent_owner, run_live},
    terminal::{
        LOG_LIMIT, assert_cursors, assert_ready_inspection, input_request, output_request,
        terminal_request, wait_for_marker,
    },
};

const INPUT: &[u8] = b"printf '%s%s\\n' 'sandbox-terminal-' 'no-wait-ready'\n";
const MARKER: &[u8] = b"sandbox-terminal-no-wait-ready";

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_terminal_read_without_wait_completes_within_budget() {
    run_live("InstaBox zero-wait terminal read", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(agent_owner(), SandboxLifetime::IdleAutoPause, None, None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    let backend = &case.backend;
    let terminal = report_budget(
        "create terminal",
        45,
        backend.create_terminal(terminal_request(&sandbox)),
    )
    .await?;
    assert_eq!(terminal.state, TerminalState::Ready);
    let inspected = report_budget(
        "inspect terminal",
        20,
        backend.inspect_terminal(sandbox.clone(), terminal.provider_ref.clone()),
    )
    .await?;
    assert_ready_inspection(&terminal, &inspected);
    report_budget(
        "write terminal input",
        45,
        backend.write_terminal(input_request(&sandbox, &terminal, INPUT)),
    )
    .await?;
    assert_eq!(
        wait_for_marker(backend, &sandbox, &terminal, MARKER).await?,
        TerminalState::Ready
    );

    let output = report_budget(
        "read terminal without waiting",
        20,
        backend.read_terminal(output_request(
            &sandbox,
            &terminal,
            0,
            LOG_LIMIT,
            Duration::ZERO,
        )),
    )
    .await?;
    assert_eq!(output.state, TerminalState::Ready);
    assert_cursors(&output, 0);
    assert!(
        output
            .bytes
            .windows(MARKER.len())
            .any(|bytes| bytes == MARKER),
        "zero-wait terminal read did not contain the shell output marker"
    );
    report_budget(
        "close terminal",
        45,
        backend.close_terminal(sandbox, terminal.provider_ref),
    )
    .await
}

/// Reports elapsed time while the adapter enforces its own operation budget.
async fn report_budget<T>(
    stage: &'static str,
    budget_seconds: u64,
    operation: impl Future<Output = Result<T>>,
) -> LiveResult<T> {
    let started = Instant::now();
    let result = operation.await;
    eprintln!(
        "InstaBox {stage}: {:.2}s, adapter budget {budget_seconds}s",
        started.elapsed().as_secs_f64()
    );
    result.stage(stage)
}
