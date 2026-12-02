//! Ordered image preparation through the production HTTPS clients.

use std::sync::Arc;

use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{
    BackendPrepareImageRequest, Error, ProviderRef, RealizeImageFileInput, ResourceOwner,
    SandboxImagePreparation, SandboxLifecycle, SandboxLifetime, SandboxState,
};
use tokio::sync::Notify;

use super::support::{
    Action, CREATED, Fault, Fixture, INSTANCE_ID, Reply, config, create_request,
    runtime_image::{self, STEPS},
};

pub(super) const SOURCE: &str = "/v1/instances/box0000001";
const EXEC: &str = "/v1/instances/box0000001/exec";

#[tokio::test]
async fn image_preparation_stages_then_verifies_then_scrubs_and_measures() {
    let conventions = Agent37RuntimeConventions::default()
        .with_image_process_names("scrub-helper-v2", "image-agent.v3")
        .unwrap();
    let fixture =
        Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await;
    let mut request =
        create_source(&fixture, SandboxLifetime::IdleAutoPause, "virtual-machine").await;
    request.input_files = vec![input("first", b"first"), input("second", b"\0\xff")];
    request.setup_script = "test -f /tmp/second".to_owned();
    request.verify_commands.push("printf verified".to_owned());
    let prepared = fixture
        .backend
        .prepare_image(request.clone())
        .await
        .unwrap();
    assert_eq!(prepared.source_provider_ref, request.source_provider_ref);
    assert_eq!(prepared.size_bytes, 4_294_967_319);
    assert_eq!(
        phase_scripts(&fixture),
        [
            "set -eu\ntest -f /tmp/second",
            "set -eu\ntrue",
            "set -eu\nprintf verified"
        ]
    );

    let calls = fixture.server.runtime_actions();
    let phases: Vec<_> = calls
        .into_iter()
        .filter(|action| matches!(action, Action::Write | Action::Launch) || STEPS.contains(action))
        .collect();
    assert_eq!(
        phases,
        [
            Action::Write,
            Action::Write,
            Action::Launch,
            Action::Launch,
            Action::Launch,
            Action::ImageScrub,
            Action::ImageQuiesce,
            Action::ImageStaging,
            Action::ImageMeasure,
        ]
    );
    assert_source_io_only(&fixture);

    let requests = fixture.server.requests();
    let maintenance: Vec<_> = requests
        .iter()
        .enumerate()
        .filter_map(|(index, request)| {
            let command = request.body["command"].as_str()?;
            let (step, args) = runtime_image::arguments(command)?;
            assert_eq!(request.body["user"], "root");
            assert!(command.starts_with("/usr/bin/env -i /usr/bin/timeout --kill-after=2s "));
            assert!(command.contains("/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S "));
            let before = &requests[if step == Action::ImageStaging {
                index - 2
            } else {
                index - 1
            }];
            assert_eq!(
                (before.method.as_str(), before.path.as_str()),
                ("GET", SOURCE)
            );
            Some(args)
        })
        .collect();
    assert_eq!(
        maintenance,
        [
            vec![
                "node",
                "sandbox-workload",
                "scrub-helper-v2",
                "image-agent.v3",
                "/var/lib/sandbox-runtime/no-drive-mount",
                "/var/lib/sandbox-runtime/no-drive-data"
            ],
            vec!["node", "sandbox-workload"],
            vec![
                "node",
                "/home/node/.sandbox-runtime",
                "/var/lib/sandbox-runtime"
            ],
            vec!["/", "/private-mount"],
        ]
    );
    let source = fixture
        .backend
        .inspect_sandbox(prepared.source_provider_ref)
        .await
        .unwrap();
    assert_eq!(source.state, SandboxState::Ready);
}

#[tokio::test]
async fn image_preparation_rechecks_running_state_before_the_next_scrub_step() {
    let (fixture, request) = ready_source().await;
    let reply = Arc::new(Notify::new());
    fixture.server.runtime_fault(
        Action::ImageScrub,
        Fault::After(
            helper_reply(
                0,
                runtime_image::acknowledgment(Action::ImageScrub),
                "",
                false,
            )
            .after(Some(reply.clone())),
        ),
    );
    let preparation = fixture.backend.prepare_image(request);
    tokio::pin!(preparation);
    tokio::select! {
        result = &mut preparation => panic!("preparation settled before scrub: {result:?}"),
        () = fixture.server.wait_action(Action::ImageScrub, 1) => {}
    }
    fixture.server.status(INSTANCE_ID, "sleeping");
    reply.notify_one();
    let result = preparation.await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Paused
            })
        ),
        "{result:?}"
    );
    assert_eq!(maintenance_steps(&fixture), [Action::ImageScrub]);
    assert_source_io_only(&fixture);
}

pub(super) async fn ready_source() -> (Fixture, BackendPrepareImageRequest) {
    let fixture = Fixture::start().await;
    let request = create_source(&fixture, SandboxLifetime::IdleAutoPause, "general").await;
    (fixture, request)
}

pub(super) async fn create_source(
    fixture: &Fixture,
    lifetime: SandboxLifetime,
    profile: &str,
) -> BackendPrepareImageRequest {
    let mut source = create_request(lifetime);
    let mut request = image_request();
    source.owner = request.owner;
    profile.clone_into(&mut source.profile);
    request.source_provider_ref = fixture
        .backend
        .create_sandbox(source)
        .await
        .unwrap()
        .provider_ref;
    request
}

pub(super) fn image_request() -> BackendPrepareImageRequest {
    let source = create_request(SandboxLifetime::IdleAutoPause);
    BackendPrepareImageRequest {
        sandbox_id: source.sandbox_id,
        source_provider_ref: ProviderRef::new(INSTANCE_ID),
        owner: ResourceOwner::platform(source.owner.workspace_id),
        input_files: Vec::new(),
        setup_script: "true".to_owned(),
        verify_commands: vec!["true".to_owned()],
    }
}

pub(super) fn input(path: &str, bytes: &[u8]) -> RealizeImageFileInput {
    RealizeImageFileInput {
        root: "/tmp".to_owned(),
        path: path.to_owned(),
        bytes: bytes.to_vec(),
    }
}

pub(super) fn phase_scripts(fixture: &Fixture) -> Vec<String> {
    fixture
        .server
        .manifests()
        .iter()
        .filter_map(runtime_image::script)
        .map(str::to_owned)
        .collect()
}

pub(super) fn maintenance_steps(fixture: &Fixture) -> Vec<Action> {
    fixture
        .server
        .runtime_calls()
        .into_iter()
        .filter(|action| STEPS.contains(action))
        .collect()
}

pub(super) fn helper_reply(exit_code: i32, stdout: &str, stderr: &str, truncated: bool) -> Reply {
    Reply::json(
        200,
        serde_json::json!({"exit_code": exit_code, "stdout": stdout, "stderr": stderr, "truncated": truncated}),
    )
}

pub(super) fn assert_source_io_only(fixture: &Fixture) {
    let calls = fixture.server.requests();
    for call in &calls[1..] {
        assert!(
            matches!(
                (call.method.as_str(), call.path.as_str()),
                ("GET", SOURCE) | ("POST", EXEC)
            ),
            "{} {}",
            call.method,
            call.path
        );
    }
    assert_eq!(fixture.server.remaining_instances(), 1);
    assert_eq!(fixture.server.remaining_templates(), 0);
}
