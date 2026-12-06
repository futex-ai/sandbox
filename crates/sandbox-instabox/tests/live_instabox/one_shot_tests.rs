//! One-shot lifetime evidence from the provider and adapter inspection.

use std::time::Duration;

use chrono::{DateTime, TimeDelta};
use sandbox_interface::{SandboxLifecycle, SandboxLifetime, SandboxState};

use super::support::{LiveCase, LiveResult, LiveStage, agent_owner, run_live};

const MAX_LIFETIME: Duration = Duration::from_secs(300);
const DEADLINE_ALLOWANCE: Duration = Duration::from_secs(60);

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_one_shot_machine_reports_lifetime_evidence() {
    run_live("InstaBox one-shot lifetime evidence", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(
        agent_owner(),
        SandboxLifetime::OneShot {
            max_lifetime: MAX_LIFETIME,
        },
        None,
        None,
    );
    let sandbox = case.create_settled(request).await?.provider_ref;
    let machine = case
        .control
        .get_machine(sandbox.as_str())
        .await
        .stage("read one-shot machine evidence")?;
    assert!(
        machine.id == sandbox.as_str(),
        "raw machine read changed identity"
    );
    assert_eq!(
        machine.auto_suspend_after_seconds,
        Some(None),
        "one-shot autoSuspendAfterSeconds must be null"
    );
    assert_eq!(
        machine.max_run_minutes,
        Some(-1),
        "one-shot maxRunMinutes must be -1"
    );
    let created_at = DateTime::parse_from_rfc3339(
        machine
            .created_at
            .as_deref()
            .expect("one-shot machine must report createdAt"),
    )
    .stage("parse one-shot createdAt")?;
    let delete_at = DateTime::parse_from_rfc3339(
        machine
            .delete_at
            .as_deref()
            .expect("one-shot machine must report deleteAt"),
    )
    .stage("parse one-shot deleteAt")?;
    let measured_lifetime = delete_at - created_at;
    eprintln!(
        "InstaBox one-shot deleteAt - createdAt: {} seconds",
        measured_lifetime.num_seconds()
    );
    assert!(
        measured_lifetime <= TimeDelta::from_std(MAX_LIFETIME + DEADLINE_ALLOWANCE).unwrap(),
        "one-shot deletion deadline exceeds the maximum lifetime and allowance"
    );
    let inspected = case
        .inspect_sandbox(sandbox.clone())
        .await
        .stage("inspect one-shot machine")?;
    assert!(
        inspected.provider_ref == sandbox,
        "one-shot inspection changed the machine identity"
    );
    assert_eq!(inspected.state, SandboxState::Ready);
    Ok(())
}
