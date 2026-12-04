//! Terminal transcript retention and new terminal creation after resume.

use std::time::Duration;

use sandbox_interface::{
    BackendTerminal, ProviderRef, SandboxLifetime, SandboxResumableLifecycle, SandboxState,
    SandboxTerminals, TerminalState, exercise_terminals,
};
use tokio::time::timeout;

use super::{
    support::{LiveCase, LiveResult, LiveStage, PROFILE, agent_owner, run_live},
    terminal::{assert_ready_inspection, input_request, terminal_request, wait_for_marker},
};

const CASE_BUDGET: Duration = Duration::from_secs(8 * 60);
const BEFORE_INPUT: &[u8] = b"printf '%s%s\\n' 'sandbox-terminal-' 'before-resume-ready'\n";
const BEFORE_MARKER: &[u8] = b"sandbox-terminal-before-resume-ready";
const AFTER_INPUT: &[u8] = b"printf '%s%s\\n' 'sandbox-terminal-' 'after-resume-ready'\n";
const AFTER_MARKER: &[u8] = b"sandbox-terminal-after-resume-ready";

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_terminals_keep_transcript_and_work_after_resume() {
    run_live("InstaBox terminal suspend and resume", async |case| {
        timeout(CASE_BUDGET, suspend_resume(case))
            .await
            .stage("terminal suspend and resume scenario deadline")?
    })
    .await;
    run_live("InstaBox terminal conformance", async |case| {
        timeout(
            CASE_BUDGET,
            exercise_terminals(case, &case.backend, PROFILE, SandboxLifetime::IdleAutoPause),
        )
        .await
        .stage("shared terminal probe deadline")?
        .stage("shared terminal probe")
    })
    .await;
}

async fn suspend_resume(case: &LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(agent_owner(), SandboxLifetime::IdleAutoPause, None, None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    let backend = &case.backend;
    let initial = terminal_with_output(backend, &sandbox, BEFORE_INPUT, BEFORE_MARKER)
        .await
        .stage("exercise terminal before suspend")?;
    let inspected = backend
        .inspect_terminal(sandbox.clone(), initial.provider_ref.clone())
        .await
        .stage("inspect initial terminal")?;
    assert_ready_inspection(&initial, &inspected);
    eprintln!("InstaBox terminal input, output, and Ready inspection passed");

    backend
        .close_terminal(sandbox.clone(), initial.provider_ref.clone())
        .await
        .stage("close initial terminal")?;
    backend
        .close_terminal(sandbox.clone(), initial.provider_ref.clone())
        .await
        .stage("close initial terminal again")?;
    let state = wait_for_marker(backend, &sandbox, &initial, BEFORE_MARKER)
        .await
        .stage("read the transcript after closing twice")?;
    assert_eq!(state, TerminalState::Exited);
    eprintln!("InstaBox terminal closed twice and retained its transcript");

    let paused = backend
        .pause_sandbox(sandbox.clone())
        .await
        .stage("suspend sandbox")?;
    assert_eq!(paused.state, SandboxState::Paused);
    assert!(
        paused.provider_ref == sandbox,
        "suspend changed the machine identity"
    );
    let resumed = backend
        .resume_sandbox(sandbox.clone())
        .await
        .stage("resume sandbox")?;
    assert_eq!(resumed.state, SandboxState::Ready);
    assert!(
        resumed.provider_ref == sandbox,
        "resume changed the machine identity"
    );
    let after_resume = terminal_with_output(backend, &sandbox, AFTER_INPUT, AFTER_MARKER)
        .await
        .stage("exercise terminal after resume")?;
    assert!(
        after_resume.provider_ref != initial.provider_ref,
        "resume reused the closed terminal"
    );
    backend
        .close_terminal(sandbox, after_resume.provider_ref)
        .await
        .stage("close terminal after resume")?;
    eprintln!("InstaBox sandbox suspended and resumed and a new terminal returned output");
    Ok(())
}

async fn terminal_with_output(
    backend: &dyn SandboxTerminals,
    sandbox: &ProviderRef,
    input: &[u8],
    marker: &[u8],
) -> LiveResult<BackendTerminal> {
    let terminal = backend
        .create_terminal(terminal_request(sandbox))
        .await
        .stage("create terminal")?;
    assert_eq!(terminal.state, TerminalState::Ready);
    backend
        .write_terminal(input_request(sandbox, &terminal, input))
        .await
        .stage("write terminal input")?;
    assert_eq!(
        wait_for_marker(backend, sandbox, &terminal, marker).await?,
        TerminalState::Ready
    );
    Ok(terminal)
}
