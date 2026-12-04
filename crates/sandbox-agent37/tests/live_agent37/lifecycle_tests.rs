//! Live lifecycle probes and the instance inventory wire checks.

use std::io;

use sandbox_interface::{
    BackendManagedSandbox, ResourceOwner, SandboxLifecycle, SandboxState,
    conformance::{exercise_one_shot_lifetime, exercise_resumable_lifecycle},
};
use serde_json::json;
use uuid::Uuid;

use super::support::{LiveCase, LiveProfile, LiveResult, LiveStage, PROFILE, WORKSPACE, run_live};

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_inventory_recovers_exact_metadata_and_profile() {
    run_live(LiveProfile::General, check_inventory).await;
}

async fn check_inventory(case: &mut LiveCase) -> LiveResult<()> {
    let owner = ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4());
    let request = case.sandbox_request(owner, None);
    let sandbox = case.create_ready(request.clone()).await?;
    let instances = case.control.instances().await?;
    let mut matches = instances
        .iter()
        .filter(|row| row["id"].as_str() == Some(sandbox.provider_ref.as_str()));
    let row = matches
        .next()
        .ok_or_else(|| io::Error::other("unfiltered list omitted the new instance"))?;
    assert!(
        matches.next().is_none(),
        "unfiltered list repeated the instance"
    );

    assert!(
        row["type"] == json!(case.instance_type),
        "instance type did not echo"
    );
    assert!(
        row["region"] == json!(case.region),
        "instance region did not echo"
    );
    assert!(
        row["mount_path"].as_str() == Some(WORKSPACE),
        "instance mount path did not echo"
    );
    let prefix = case.conventions.metadata_key_prefix();
    for (suffix, expected) in [
        ("deployment", request.deployment_id.clone()),
        ("sandbox", request.sandbox_id.to_string()),
        ("operation", request.operation_id.to_string()),
        ("workspace", owner.workspace_id.to_string()),
        ("consumer", request.consumer.as_str().to_owned()),
    ] {
        let key = format!("{prefix}_{suffix}");
        assert!(
            row["metadata"][&key].as_str() == Some(expected.as_str()),
            "instance metadata did not echo {suffix} as a string"
        );
    }

    let recovered = case
        .recover_sandbox_create(request.clone())
        .await
        .stage("recover create from exact metadata and settings")?;
    assert_eq!(recovered.as_ref(), Some(&sandbox));
    let inventory = case
        .backend
        .list_managed_sandboxes(request.deployment_id)
        .await
        .stage("read managed sandbox inventory")?;
    assert_eq!(
        inventory,
        [BackendManagedSandbox {
            provider_ref: sandbox.provider_ref.clone(),
            state: SandboxState::Ready,
            sandbox_id: Some(request.sandbox_id),
            operation_id: Some(request.operation_id),
            consumer: Some(request.consumer),
            lifetime: Some(request.lifetime),
        }]
    );
    let inspected = case
        .backend
        .inspect_sandbox(sandbox.provider_ref.clone())
        .await
        .stage("inspect the new instance")?;
    assert_eq!(inspected, sandbox);
    Ok(())
}

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_one_shot_create_and_destroy() {
    run_live(LiveProfile::General, async |case: &mut LiveCase| {
        exercise_one_shot_lifetime(case, PROFILE)
            .await
            .stage("one-shot create, recovery, and destruction")
    })
    .await;
}

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_pause_and_resume_preserve_identity() {
    run_live(LiveProfile::General, async |case: &mut LiveCase| {
        exercise_resumable_lifecycle(case, &case.backend, PROFILE)
            .await
            .stage("pause, resume, and one-shot transition checks")
    })
    .await;
}
