//! Live bootstrap, collected and streaming execution, and file transfer.

use std::time::Duration;

use sandbox_interface::{
    BackendReadOnlyExecRequest, ResourceOwner, SandboxProcesses,
    conformance::{exercise_files, exercise_processes},
};
use uuid::Uuid;

use super::support::{LiveCase, LiveProfile, LiveResult, LiveStage, WORKSPACE, run_live};

#[tokio::test]
#[ignore = "requires AGENT37_API_KEY and AGENT37_TEMPLATE and incurs live provider usage"]
async fn live_agent37_bootstraps_and_runs_processes_and_files() {
    run_live(LiveProfile::General, check_runtime).await;
}

async fn check_runtime(case: &mut LiveCase) -> LiveResult<()> {
    let owner = ResourceOwner::agent(Uuid::new_v4(), Uuid::new_v4());
    let sandbox = case
        .create_ready(case.sandbox_request(owner, None))
        .await?
        .provider_ref;

    let output = case
        .backend
        .read_only_exec(BackendReadOnlyExecRequest {
            sandbox_provider_ref: sandbox.clone(),
            cwd: WORKSPACE.to_owned(),
            executable: "/bin/sh".to_owned(),
            args: vec![
                "-c".to_owned(),
                concat!(
                    "test -z \"${AGENT37_MANAGED_TOKEN+x}${AGENT37_STARTER_TOKEN+x}",
                    "${OPENCLAW_STARTER_TOKEN+x}\" && printf %s sandbox-live-ready"
                )
                .to_owned(),
            ],
            output_limit: 64,
            timeout: Duration::from_secs(60),
        })
        .await
        .stage("bootstrap and check managed token overrides in PID 1 and both exec users")?;
    assert_eq!(
        output.exit_code, 0,
        "workload inherited a managed token name"
    );
    assert!(
        output.bytes == b"sandbox-live-ready",
        "unexpected read-only output"
    );

    exercise_processes(&case.backend, sandbox.clone())
        .await
        .stage("collected and streaming process conformance")?;
    exercise_files(&case.backend, sandbox)
        .await
        .stage("regular file transfer conformance")
}
