//! Validation and state fences for the process capability.

use std::time::Duration;

use sandbox_interface::{
    BackendReadOnlyExecRequest, Error, ProcessRunContextError, SandboxProcesses, SandboxState,
};

use super::support::{Fixture, Frame, PollStep, run_request, stream_request};

#[tokio::test]
async fn rejects_invalid_context_and_bounds_before_access() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;

    let mut request = stream_request(&reference);
    request.cwd = Some("private-relative".to_owned());
    request.command.clear();
    request.idle_timeout = Duration::ZERO;
    assert!(matches!(
        fixture.backend.stream_process(request).await,
        Err(Error::InvalidProcessRunContext {
            reason: ProcessRunContextError::InvalidWorkingDirectory
        })
    ));

    let mut request = run_request(&reference);
    request.args.push("x".repeat(128 * 1024));
    assert!(matches!(
        fixture.backend.run_process(request).await,
        Err(Error::CommandTooLarge { limit: 131_072 })
    ));

    let mut request = stream_request(&reference);
    request.deadline = Duration::from_secs(3601);
    assert!(matches!(
        fixture.backend.stream_process(request).await,
        Err(Error::InvalidSeconds {
            field: "deadline",
            maximum: 3600,
            ..
        })
    ));

    let mut request = run_request(&reference);
    request.deadline = Duration::from_secs(301);
    assert!(matches!(
        fixture.backend.run_process(request).await,
        Err(Error::InvalidSeconds {
            field: "deadline",
            maximum: 300,
            ..
        })
    ));

    let mut request = stream_request(&reference);
    request.idle_timeout = Duration::ZERO;
    assert!(matches!(
        fixture.backend.stream_process(request).await,
        Err(Error::InvalidProcessIdleTimeout)
    ));

    let mut request = read_request(&reference);
    request.output_limit = 64 * 1024 * 1024 + 1;
    assert!(matches!(
        fixture.backend.read_only_exec(request).await,
        Err(Error::InvalidLength {
            field: "output_limit",
            maximum: 67_108_864,
            ..
        })
    ));
    assert_eq!(fixture.server.requests().len(), 1);
}

#[tokio::test]
async fn stateless_exec_returns_ordered_combined_bytes_or_a_typed_refusal() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let frames = vec![
        Frame::Start(12),
        Frame::Stderr(vec![255, 1, 2]),
        Frame::Stdout(vec![0, 3, 4]),
        Frame::Exit(7, true),
        Frame::Success,
    ];
    fixture.server.fixed_polls(vec![PollStep::running(frames)]);
    let result = fixture
        .backend
        .read_only_exec(read_request(&reference))
        .await
        .unwrap();
    assert_eq!(result.exit_code, 7);
    assert_eq!(result.bytes, [255, 1, 2, 0, 3, 4]);
    let manifest = fixture.server.manifests().pop().unwrap();
    assert_eq!(manifest["args"][4], "/explicit");
    assert_eq!(manifest["envs"], serde_json::json!({}));
    let mut request = read_request(&reference);
    request.output_limit = 5;
    assert!(matches!(
        fixture.backend.read_only_exec(request).await,
        Err(Error::ReadOnlyOutputTooLarge)
    ));

    fixture.server.status(reference.as_str(), "sleeping");
    let count = fixture.server.runtime_calls().len();
    let error = fixture
        .backend
        .read_only_exec(read_request(&reference))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        Error::SandboxStateConflict {
            state: SandboxState::Paused
        }
    ));
    assert_eq!(fixture.server.runtime_calls().len(), count);
    let result = fixture
        .backend
        .run_process(run_request(&reference))
        .await
        .unwrap();
    assert_eq!(result.exit_code, Some(7));
}

pub(super) fn read_request(
    reference: &sandbox_interface::ProviderRef,
) -> BackendReadOnlyExecRequest {
    BackendReadOnlyExecRequest {
        sandbox_provider_ref: reference.clone(),
        cwd: "/explicit".to_owned(),
        executable: "/bin/true".to_owned(),
        args: Vec::new(),
        output_limit: 6,
        timeout: Duration::from_secs(30),
    }
}
